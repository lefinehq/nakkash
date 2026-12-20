//! The mutation operators (Plan B Task 15), as data: one static table,
//! [`OPERATORS`], each entry an operator's id, the test of where it
//! applies and the edit it makes there.
//!
//! An operator sees one site of the syntax tree with its context
//! ([`Site`]): an expression, a statement, a trait impl or a `use`, and
//! whether it lies in code evaluated while compiling (a `const fn`,
//! `const` or `static`) or is an element of such an array, with the traits
//! of its crate. The walker never offers a
//! site inside `unsafe` code (ruling G7), test code, a type, a pattern or
//! an attribute.

use std::ops::Range;

use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, quote};
use syn::spanned::Spanned;
use syn::{BinOp, Expr, ExprLit, ImplItem, Lit, Stmt};

use crate::rules::Operator as Id;

/// A site an operator may edit.
#[derive(Clone, Copy)]
pub enum Node<'a> {
    /// An expression.
    Expr(&'a Expr),
    /// A statement.
    Stmt(&'a Stmt),
    /// A trait impl.
    TraitImpl(&'a syn::ItemImpl),
    /// A `use`.
    Use(&'a syn::ItemUse),
}

/// The traits of a crate, each by its module path from the crate's root
/// and its name (`["fast", "Blend"]`).
pub type Traits = [Vec<String>];

/// Where a site lies.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Context {
    /// In code evaluated while compiling: a `const fn`, `const` or
    /// `static`.
    pub constant: bool,
    /// An element of an array that is a `const`'s or `static`'s value.
    pub element: bool,
}

/// A site with its context.
#[derive(Clone, Copy)]
pub struct Site<'a> {
    /// The syntax.
    pub node: Node<'a>,
    /// Where it lies.
    pub context: Context,
    /// The traits of its crate.
    pub traits: &'a Traits,
}

/// One edit: replace a byte range of a file's text.
pub type Replace = (Range<usize>, String);

/// A mutation operator: its id, where it applies, and the edits it makes
/// there (one mutation; empty when it cannot make one).
pub struct Operator {
    /// The operator's id, as `rules.toml` names it.
    pub id: Id,
    /// Whether it applies at a site.
    pub applies: fn(&Site<'_>) -> bool,
    /// The edits of its mutation at a site of `text`, the file's text.
    pub rewrite: fn(&Site<'_>, &str) -> Vec<Replace>,
}

/// Every operator, in the order `rules.toml` lists them.
pub static OPERATORS: &[Operator] = &[
    Operator {
        id: Id::Literal,
        applies: |site| number(site).is_some() && !site.context.constant,
        rewrite: |site, _| number(site).map(nudged).into_iter().flatten().collect(),
    },
    Operator {
        id: Id::Compare,
        applies: |site| swapped_op(site, COMPARE).is_some(),
        rewrite: |site, _| swapped_op(site, COMPARE).into_iter().collect(),
    },
    Operator {
        id: Id::Arith,
        applies: |site| swapped_op(site, ARITH).is_some(),
        rewrite: |site, _| swapped_op(site, ARITH).into_iter().collect(),
    },
    Operator {
        id: Id::SwapArgs,
        applies: |site| arguments(site).is_some_and(|args| args.len() >= 2),
        rewrite: swap_args,
    },
    Operator {
        id: Id::DeleteStmt,
        applies: |site| deletable(site).is_some(),
        rewrite: |site, _| {
            deletable(site)
                .map(|range| (range, String::new()))
                .into_iter()
                .collect()
        },
    },
    Operator {
        id: Id::Shadow,
        applies: |site| shadowed(site).is_some(),
        rewrite: shadow,
    },
    Operator {
        id: Id::ConstEval,
        applies: |site| number(site).is_some() && site.context.constant && !site.context.element,
        rewrite: |site, _| number(site).map(nudged).into_iter().flatten().collect(),
    },
    Operator {
        id: Id::Table,
        applies: |site| number(site).is_some() && site.context.element,
        rewrite: |site, _| number(site).map(nudged).into_iter().flatten().collect(),
    },
    Operator {
        id: Id::Override,
        applies: |site| overridable(site).is_some(),
        rewrite: |site, _| overridable(site).into_iter().collect(),
    },
    Operator {
        id: Id::Import,
        applies: |site| moved_import(site).is_some(),
        rewrite: |site, _| moved_import(site).into_iter().collect(),
    },
    Operator {
        id: Id::MacroImpl,
        applies: |site| shadowed(site).is_some(),
        rewrite: macro_impl,
    },
];

/// The operator with `id`.
pub fn operator(id: Id) -> Option<&'static Operator> {
    OPERATORS.iter().find(|operator| operator.id == id)
}

/// Comparison operators and what each becomes.
const COMPARE: &[(&str, &str)] = &[
    ("<", "<="),
    ("<=", "<"),
    (">", ">="),
    (">=", ">"),
    ("==", "!="),
    ("!=", "=="),
];

/// Arithmetic operators and what each becomes.
const ARITH: &[(&str, &str)] = &[("+", "-"), ("-", "+"), ("*", "/"), ("/", "*")];

/// The byte range of `span` in its file.
fn range(span: Span) -> Range<usize> {
    span.byte_range()
}

/// A number literal at the site.
fn number<'a>(site: &Site<'a>) -> Option<&'a Lit> {
    match site.node {
        Node::Expr(Expr::Lit(ExprLit {
            lit: lit @ (Lit::Int(_) | Lit::Float(_)),
            ..
        })) => Some(lit),
        _ => None,
    }
}

/// The edit of a number literal: an integer one step towards zero (or up
/// from zero), a float times (1 + 2⁻²⁰) (2⁻²⁰ for zero); its suffix kept.
fn nudged(lit: &Lit) -> Option<Replace> {
    let text = match lit {
        Lit::Int(int) => {
            let value: u128 = int.base10_parse().ok()?;
            let next = match value {
                0 => 1,
                n => n - 1,
            };
            format!("{next}{}", int.suffix())
        }
        Lit::Float(float) => {
            let value: f64 = float.base10_parse().ok()?;
            let step = 2f64.powi(-20);
            let next = match value == 0.0 {
                true => step,
                false => value * (1.0 + step),
            };
            format!("{next:?}{}", float.suffix())
        }
        _ => return None,
    };
    Some((range(lit.span()), text))
}

/// The operator at a binary site that `table` swaps, with its new text.
fn swapped_op(site: &Site<'_>, table: &[(&str, &str)]) -> Option<Replace> {
    let Node::Expr(Expr::Binary(binary)) = site.node else {
        return None;
    };
    if matches!(binary.op, BinOp::And(_) | BinOp::Or(_)) {
        return None;
    }
    let spelled = binary.op.to_token_stream().to_string().replace(' ', "");
    let (_, to) = table.iter().find(|(from, _)| *from == spelled)?;
    Some((range(binary.op.span()), (*to).to_owned()))
}

/// The arguments of a call at the site.
fn arguments<'a>(site: &Site<'a>) -> Option<Vec<&'a Expr>> {
    match site.node {
        Node::Expr(Expr::Call(call)) => Some(call.args.iter().collect()),
        Node::Expr(Expr::MethodCall(call)) => Some(call.args.iter().collect()),
        _ => None,
    }
}

/// Swaps a call's first two arguments, keeping what lies between them.
fn swap_args(site: &Site<'_>, text: &str) -> Vec<Replace> {
    let Some(args) = arguments(site) else {
        return Vec::new();
    };
    let (Some(a), Some(b)) = (args.first(), args.get(1)) else {
        return Vec::new();
    };
    let (a, b) = (range(a.span()), range(b.span()));
    let (Some(first), Some(between), Some(second)) = (
        text.get(a.clone()),
        text.get(a.end..b.start),
        text.get(b.clone()),
    ) else {
        return Vec::new();
    };
    match first == second {
        // Swapping equal arguments changes nothing.
        true => Vec::new(),
        false => vec![(a.start..b.end, format!("{second}{between}{first}"))],
    }
}

/// The byte range of a statement that may be deleted: an expression
/// statement (a call or an assignment) ended by `;`, outside code
/// evaluated while compiling.
fn deletable(site: &Site<'_>) -> Option<Range<usize>> {
    let Node::Stmt(Stmt::Expr(expr, Some(_))) = site.node else {
        return None;
    };
    let assigns = |op: &BinOp| {
        matches!(
            op,
            BinOp::AddAssign(_)
                | BinOp::SubAssign(_)
                | BinOp::MulAssign(_)
                | BinOp::DivAssign(_)
                | BinOp::RemAssign(_)
                | BinOp::BitAndAssign(_)
                | BinOp::BitOrAssign(_)
                | BinOp::BitXorAssign(_)
                | BinOp::ShlAssign(_)
                | BinOp::ShrAssign(_)
        )
    };
    let effect = match expr {
        Expr::Call(_) | Expr::MethodCall(_) | Expr::Assign(_) => true,
        Expr::Binary(binary) => assigns(&binary.op),
        _ => false,
    };
    let stmt = match site.node {
        Node::Stmt(stmt) => stmt,
        _ => return None,
    };
    (effect && !site.context.constant).then(|| range(stmt.span()))
}

/// The trait impl at the site and its first method with a receiver, which
/// a new inherent method of the same name would shadow.
fn shadowed<'a>(site: &Site<'a>) -> Option<(&'a syn::ItemImpl, &'a syn::ImplItemFn)> {
    let Node::TraitImpl(item) = site.node else {
        return None;
    };
    if item.unsafety.is_some() || !matches!(*item.self_ty, syn::Type::Path(_)) {
        return None;
    }
    let method = item.items.iter().find_map(|member| match member {
        ImplItem::Fn(f) if f.sig.receiver().is_some() && f.sig.unsafety.is_none() => Some(f),
        _ => None,
    })?;
    Some((item, method))
}

/// A new inherent impl with a public method of the same name and
/// signature as the trait impl's first method, whose body differs: it
/// panics.
fn shadowing(item: &syn::ItemImpl, method: &syn::ImplItemFn) -> TokenStream {
    let generics = &item.generics;
    let (params, _, clause) = generics.split_for_impl();
    let self_ty = &item.self_ty;
    let mut sig = method.sig.clone();
    sig.constness = None;
    quote! {
        #[allow(dead_code, unused_variables)]
        impl #params #self_ty #clause {
            pub #sig {
                unimplemented!("a shadowing method")
            }
        }
    }
}

/// The shadowing impl written by a `macro_rules!` defined and called at
/// the start of the trait method's body: a body-only change whose impl
/// acts on every caller.
fn macro_impl(site: &Site<'_>, _: &str) -> Vec<Replace> {
    let Some((item, method)) = shadowed(site) else {
        return Vec::new();
    };
    let added = shadowing(item, method);
    let at = range(method.block.brace_token.span.open()).end;
    vec![(
        at..at,
        format!(" macro_rules! shadowing {{ () => {{ {added} }}; }} shadowing!(); "),
    )]
}

/// A new inherent impl after the trait impl, with a public method of the
/// same name and signature whose body differs: it panics.
fn shadow(site: &Site<'_>, _: &str) -> Vec<Replace> {
    let Some((item, method)) = shadowed(site) else {
        return Vec::new();
    };
    let added = shadowing(item, method);
    let end = range(item.span()).end;
    vec![(end..end, format!("\n\n{added}\n"))]
}

/// Trait methods a trait provides that an impl may define instead, each
/// with a definition whose result differs from the provided one: `lt` as
/// `gt`, a `fold` that never folds (which `sum` and `count` run).
const OVERRIDES: &[(&str, &str, &str)] = &[
    (
        "PartialOrd",
        "lt",
        "fn lt(&self, other: &Self) -> bool { ::core::cmp::PartialOrd::gt(self, other) }",
    ),
    (
        "Iterator",
        "fold",
        "fn fold<B, F: FnMut(B, Self::Item) -> B>(self, init: B, _: F) -> B { init }",
    ),
];

/// At a trait impl of a trait [`OVERRIDES`] lists, written without generic
/// arguments and not defining the method: the definition added before
/// its closing brace.
fn overridable(site: &Site<'_>) -> Option<Replace> {
    let Node::TraitImpl(item) = site.node else {
        return None;
    };
    let (None, path, _) = item.trait_.as_ref()? else {
        return None;
    };
    let last = path.segments.last()?;
    if !last.arguments.is_none() {
        return None;
    }
    let (_, method, text) = OVERRIDES.iter().find(|(name, ..)| last.ident == name)?;
    let defined = item.items.iter().any(|member| match member {
        ImplItem::Fn(f) => f.sig.ident == method,
        _ => false,
    });
    if defined {
        return None;
    }
    let end = range(item.brace_token.span.close()).start;
    Some((end..end, format!("\n    {text}\n")))
}

/// At a `use crate::…::Name` (or `as` another name) of a trait of the
/// crate, when another module of the crate has a trait of the same name:
/// the path moved to that one.
fn moved_import(site: &Site<'_>) -> Option<Replace> {
    let Node::Use(item) = site.node else {
        return None;
    };
    let mut segments = Vec::new();
    let mut tree = &item.tree;
    let name = loop {
        match tree {
            syn::UseTree::Path(path) => {
                segments.push(path.ident.to_string());
                tree = &path.tree;
            }
            syn::UseTree::Name(name) => break &name.ident,
            syn::UseTree::Rename(rename) => break &rename.ident,
            _ => return None,
        }
    };
    let (Some("crate"), module) = (segments.first().map(String::as_str), segments.get(1..)?) else {
        return None;
    };
    let path = |trait_path: &Vec<String>| {
        trait_path
            .split_last()
            .map(|(n, m)| (n.clone(), m.to_vec()))
    };
    let named = |trait_path: &&Vec<String>| path(trait_path).is_some_and(|(n, _)| name == &n);
    let ours = site
        .traits
        .iter()
        .filter(named)
        .any(|t| path(t).is_some_and(|(_, m)| m == module));
    let other =
        (site.traits.iter().filter(named)).find(|t| path(t).is_some_and(|(_, m)| m != module))?;
    if !ours {
        return None;
    }
    let start = range(item.tree.span()).start;
    let end = range(name.span()).end;
    Some((start..end, format!("crate::{}", other.join("::"))))
}

#[cfg(test)]
#[path = "../../tests/unit/mutate/operators.rs"]
mod tests;
