//! One walk over a region's items, recording what the text checks hold to
//! the table: items inside bodies, macros and their arguments, attributes
//! and the lints they name, array lengths, method names, and every path the
//! region names that no local binding of it names.
//!
//! Locals are told apart by scope, as the compiler resolves values: a
//! function's and a closure's parameters hold in its body, a `let`'s
//! bindings in the statements after it, a `match` arm's in its guard and
//! body, an `if let`'s and a `while let`'s in their blocks, a `for`'s in
//! its body. A one-segment path in a value position is a local only where
//! such a binding is in scope; a type is never a local. A macro of the
//! table has its arguments parsed in its form, so the paths inside them
//! are walked too; a macro whose arguments do not parse is recorded.
//!
//! A callable is only called: a path in a value position that is no
//! local, no constant (SCREAMING_CASE, and no function of the region) and
//! no unit value (CamelCase, held to the base's later) names a function or
//! a constructor, and is recorded unless it is a call's callee or the last
//! argument of one of [`Table::callers`]; so is a closure that is not one
//! of those or the value of a `let` binding one name, and a local bound to
//! such a closure wherever it is not called or passed so. So no function
//! or closure becomes a value that a cast, or the coercion of two closures
//! to one function pointer, could turn into an address.

use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::Span;
use quote::ToTokens;
use syn::parse::ParseStream;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Expr, Item, Pat, Token};

use super::table::{MacroForm, SimplePath, Table};

/// The first line of `span`.
pub(super) fn line(span: Span) -> u32 {
    u32::try_from(span.start().line).unwrap_or(u32::MAX)
}

/// `tokens` as a path is written: no space around `::` or inside `<…>`,
/// one after a comma, so `<u32 as Default>::default` reads as written.
fn written(tokens: &impl ToTokens) -> String {
    let text = tokens.to_token_stream().to_string();
    [
        (" :: ", "::"),
        (":: ", "::"),
        (" ::", "::"),
        (" <", "<"),
        ("< ", "<"),
        (" >", ">"),
        (" ,", ","),
    ]
    .iter()
    .fold(text, |text, (from, to)| text.replace(from, to))
}

/// A path as a table names it (none when it has a leading `::`, a
/// qualified self or no segment), as it is written, and its line.
#[derive(Debug, Clone)]
pub(super) struct Named {
    /// Its line.
    pub line: u32,
    /// Its identifiers, generic arguments left out.
    pub path: Option<SimplePath>,
    /// The path as written.
    pub written: String,
}

impl Named {
    /// `path`, named.
    pub fn of(path: &syn::Path) -> Named {
        let bare: Option<Vec<String>> = match path.leading_colon {
            Some(_) => None,
            None => Some(path.segments.iter().map(|s| s.ident.to_string()).collect()),
        };
        let path_of = bare
            .filter(|segments| !segments.is_empty())
            .and_then(|segments| SimplePath::try_from(segments.join("::")).ok());
        Named {
            line: line(path.span()),
            path: path_of,
            written: written(path),
        }
    }

    /// `path` behind a qualified self (`<T as Trait>::f`), which no list
    /// spells, written as `whole` is.
    fn qualified(path: &syn::Path, whole: &impl ToTokens) -> Named {
        Named {
            path: None,
            written: written(whole),
            ..Named::of(path)
        }
    }

    /// Whether `allowed` lists it.
    pub fn in_list<'a>(&self, mut allowed: impl Iterator<Item = &'a SimplePath>) -> bool {
        self.path
            .as_ref()
            .is_some_and(|path| allowed.any(|a| a == path))
    }
}

/// What a walk saw.
#[derive(Debug, Default)]
pub(super) struct Seen {
    /// Items inside bodies, and syntax kept as tokens, with their lines.
    pub nested: Vec<(u32, String)>,
    /// Macro invocations, by path.
    pub macros: Vec<Named>,
    /// The identifiers of every macro invocation's arguments.
    pub macro_words: Vec<(u32, String)>,
    /// Macros of the table whose arguments do not parse in its form, with
    /// why.
    pub unparsed: Vec<(Named, String)>,
    /// Attributes, by path.
    pub attributes: Vec<Named>,
    /// The lints `allow` and `expect` name; none for arguments that are no
    /// list of paths.
    pub lints: Vec<Named>,
    /// Array lengths and repeat counts, with their value when they are an
    /// integer literal.
    pub lengths: Vec<(u32, String, Option<u64>)>,
    /// The methods called: their lines and names, how many arguments each
    /// call passes, and whether on `self`.
    pub methods: Vec<Method>,
    /// Every path that no local binding names.
    pub paths: Vec<Named>,
    /// What takes or turns into an address: a raw borrow, a raw pointer
    /// or function pointer type, a cast of an item that is no constant.
    pub addresses: Vec<(u32, String)>,
    /// The named fields read or written (tuple indexes left out).
    pub fields: Vec<(u32, String)>,
    /// Casts to a type other than `f32` or `f64` whose operand could have
    /// a function's type: a call, a block, an `if`, a `match`, ….
    pub casts: Vec<(u32, String)>,
    /// Functions, constructors and closures used as values, not called.
    pub callables: Vec<(u32, String)>,
    /// CamelCase paths written as values: unit variants and structs, or
    /// constructors, held to the units the base region writes.
    pub units: Vec<Named>,
    /// The paths written as patterns of their own (`Edges::Repeat =>`):
    /// unit variants and structs, or constants, never constructors.
    pub patterns: Vec<Named>,
}

/// A method call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Method {
    /// Its line.
    pub line: u32,
    /// The method's name.
    pub name: String,
    /// How many arguments it passes, the receiver left out.
    pub arguments: usize,
    /// Whether its receiver is `self`, so it names a method of the impl
    /// it stands in.
    pub on_self: bool,
}

/// The tail of every refusal of a callable used as a value.
const ONLY_CALLED: &str = "a function or closure may only be called, or passed last to a method the table lists as calling it, since its value can turn into an address";

/// Whether `name` is written in SCREAMING_CASE, as a constant is.
fn screaming(name: &str) -> bool {
    name.chars().any(|c| c.is_ascii_uppercase())
        && (name.chars()).all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// `expr` without the parentheses and invisible groups around it, the
/// attributes on them visited by `walk`.
fn stripped<'e>(walk: &mut Walk<'_>, mut expr: &'e Expr) -> &'e Expr {
    while let Expr::Paren(syn::ExprParen {
        attrs, expr: inner, ..
    })
    | Expr::Group(syn::ExprGroup {
        attrs, expr: inner, ..
    }) = expr
    {
        for attr in attrs {
            walk.visit_attribute(attr);
        }
        expr = inner;
    }
    expr
}

/// Whether a cast to `ty` could turn a function into its address: any
/// type but `f32` and `f64`, to which no function casts.
fn integer_target(ty: &syn::Type) -> bool {
    let float = match ty {
        syn::Type::Path(path) if path.qself.is_none() => {
            path.path.is_ident("f32") || path.path.is_ident("f64")
        }
        _ => false,
    };
    !float
}

/// A walk over a region's items, with the scopes of its local bindings.
pub(super) struct Walk<'t> {
    /// The table, for the forms of macros' arguments.
    table: &'t Table,
    /// The bindings in scope, innermost last, each with whether it is
    /// bound to a closure.
    scopes: Vec<BTreeMap<String, bool>>,
    /// The names of the region's functions, which are no constants even in
    /// SCREAMING_CASE.
    functions: BTreeSet<String>,
    /// What it saw.
    pub seen: Seen,
}

/// The names a pattern binds.
fn bindings(pat: &Pat) -> Vec<String> {
    /// Collects the identifiers of `Pat::Ident`s.
    struct Binds(Vec<String>);
    impl<'ast> Visit<'ast> for Binds {
        fn visit_pat_ident(&mut self, node: &'ast syn::PatIdent) {
            self.0.push(node.ident.to_string());
            visit::visit_pat_ident(self, node);
        }
    }
    let mut binds = Binds(Vec::new());
    binds.visit_pat(pat);
    binds.0
}

impl<'t> Walk<'t> {
    /// A walk with no binding in scope, over a region whose functions are
    /// named `functions`.
    pub fn new(table: &'t Table, functions: BTreeSet<String>) -> Walk<'t> {
        Walk {
            table,
            scopes: Vec::new(),
            functions,
            seen: Seen::default(),
        }
    }

    /// Runs `body` in a new scope.
    fn scoped(&mut self, body: impl FnOnce(&mut Self)) {
        self.scopes.push(BTreeMap::new());
        body(self);
        self.scopes.pop();
    }

    /// Binds what `pat` binds in the innermost scope, to no closure.
    fn bind(&mut self, pat: &Pat) {
        let names = bindings(pat);
        if let Some(scope) = self.scopes.last_mut() {
            scope.extend(names.into_iter().map(|name| (name, false)));
        }
    }

    /// Binds `name` in the innermost scope, to a closure when `closure`.
    fn bind_name(&mut self, name: &str, closure: bool) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_owned(), closure);
        }
    }

    /// Whether `name` is bound in some scope, and then whether to a
    /// closure (the innermost binding's).
    fn binding(&self, name: &str) -> Option<bool> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }

    /// Whether `name` is bound in some scope.
    fn bound(&self, name: &str) -> bool {
        self.binding(name).is_some()
    }

    /// Whether the last segment `name` of a path is a constant's:
    /// SCREAMING_CASE, and no function of the region.
    fn constant(&self, name: &str) -> bool {
        screaming(name) && !self.functions.contains(name)
    }

    /// Walks `expr` where a callable may stand: a call's callee, or the
    /// last argument of one of the table's callers.
    fn callable(&mut self, expr: &Expr) {
        match stripped(self, expr) {
            Expr::Path(path) => self.visit_expr_path(path),
            Expr::Closure(closure) => self.visit_expr_closure(closure),
            other => self.visit_expr(other),
        }
    }

    /// Records the path `node` in a value position when it names a
    /// callable: no local but a closure, no constant and no unit value.
    fn value_path(&mut self, node: &syn::ExprPath) {
        let Some(last) = node.path.segments.last() else {
            return;
        };
        let name = last.ident.to_string();
        let single = node.qself.is_none()
            && node.path.leading_colon.is_none()
            && node.path.segments.len() == 1
            && last.arguments.is_none();
        let at = line(node.span());
        match (single, self.binding(&name)) {
            (true, Some(true)) => self.seen.callables.push((
                at,
                format!("the region uses the closure `{name}` as a value without calling it; {ONLY_CALLED}"),
            )),
            (true, Some(false)) => {}
            _ if self.constant(&name) => {}
            _ if node.qself.is_none() && name.starts_with(|c: char| c.is_ascii_uppercase()) => {
                self.seen.units.push(Named::of(&node.path));
            }
            _ => self.seen.callables.push((
                at,
                format!(
                    "the region uses `{}` as a value without calling it; {ONLY_CALLED}",
                    written(node)
                ),
            )),
        }
    }

    /// Whether the call of `func` takes a callable last: its path's last
    /// segment is one of the table's callers.
    fn calls_its_last(&self, func: &Expr) -> bool {
        let mut func = func;
        while let Expr::Paren(syn::ExprParen { expr: inner, .. })
        | Expr::Group(syn::ExprGroup { expr: inner, .. }) = func
        {
            func = inner;
        }
        match func {
            Expr::Path(path) => (path.path.segments.last())
                .is_some_and(|last| Table::holds(&self.table.callers, &last.ident.to_string())),
            _ => false,
        }
    }

    /// Walks `args`, the last where a callable may stand when `caller`.
    fn arguments_of(&mut self, args: &Punctuated<Expr, Token![,]>, caller: bool) {
        let count = args.len();
        for (at, arg) in args.iter().enumerate() {
            match caller && at + 1 == count {
                true => self.callable(arg),
                false => self.visit_expr(arg),
            }
        }
    }

    /// Binds a signature's parameters.
    fn bind_inputs(&mut self, sig: &syn::Signature) {
        for input in &sig.inputs {
            match input {
                syn::FnArg::Receiver(_) => self.bind_name("self", false),
                syn::FnArg::Typed(typed) => self.bind(&typed.pat),
            }
        }
    }

    /// The item `expr` names when it is a path that is no local and no
    /// constant (its last segment not in SCREAMING_CASE, nor a function of
    /// the region): casting it with `as` would turn a function into its
    /// address.
    fn cast_item(&self, expr: &Expr) -> Option<String> {
        let mut expr = expr;
        while let Expr::Paren(syn::ExprParen { expr: inner, .. })
        | Expr::Group(syn::ExprGroup { expr: inner, .. }) = expr
        {
            expr = inner;
        }
        let Expr::Path(path) = expr else {
            return None;
        };
        let last = path.path.segments.last()?.ident.to_string();
        let single = path.qself.is_none()
            && path.path.leading_colon.is_none()
            && path.path.segments.len() == 1;
        let local = single && self.bound(&last);
        (!local && !self.constant(&last)).then(|| written(&path.path))
    }

    /// Records the length `expr` of an array or a repeat.
    fn length(&mut self, expr: &Expr) {
        let value = match expr {
            Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Int(int),
                ..
            }) => int.base10_parse::<u64>().ok(),
            _ => None,
        };
        let written = expr.to_token_stream().to_string();
        self.seen.lengths.push((line(expr.span()), written, value));
    }

    /// Parses and walks the arguments of `mac`, whose form is `form`.
    fn arguments(&mut self, mac: &syn::Macro, form: MacroForm) {
        let parsed = match form {
            MacroForm::Arguments => mac
                .parse_body_with(Punctuated::<Expr, Token![,]>::parse_terminated)
                .map(|exprs| (exprs.into_iter().collect::<Vec<_>>(), None)),
            MacroForm::List => mac.parse_body_with(|input: ParseStream| {
                if input.is_empty() {
                    return Ok((Vec::new(), None));
                }
                let first: Expr = input.parse()?;
                if input.peek(Token![;]) {
                    input.parse::<Token![;]>()?;
                    let count: Expr = input.parse()?;
                    return Ok((vec![first, count], None));
                }
                let mut exprs = vec![first];
                while !input.is_empty() {
                    input.parse::<Token![,]>()?;
                    if input.is_empty() {
                        break;
                    }
                    exprs.push(input.parse()?);
                }
                Ok((exprs, None))
            }),
            MacroForm::Pattern => mac.parse_body_with(|input: ParseStream| {
                let value: Expr = input.parse()?;
                input.parse::<Token![,]>()?;
                let pat = Pat::parse_multi_with_leading_vert(input)?;
                let guard = match input.peek(Token![if]) {
                    true => {
                        input.parse::<Token![if]>()?;
                        Some(input.parse::<Expr>()?)
                    }
                    false => None,
                };
                if input.peek(Token![,]) {
                    input.parse::<Token![,]>()?;
                }
                Ok((vec![value], Some((pat, guard))))
            }),
        };
        match parsed {
            Ok((exprs, pattern)) => {
                for expr in &exprs {
                    self.visit_expr(expr);
                }
                if let Some((pat, guard)) = pattern {
                    self.scoped(|walk| {
                        walk.visit_pat(&pat);
                        walk.bind(&pat);
                        if let Some(guard) = &guard {
                            walk.visit_expr(guard);
                        }
                    });
                }
            }
            Err(e) => self
                .seen
                .unparsed
                .push((Named::of(&mac.path), e.to_string())),
        }
    }
}

impl<'ast> Visit<'ast> for Walk<'_> {
    fn visit_item(&mut self, item: &'ast Item) {
        let (kind, name) = super::text::item_kind(item);
        self.seen
            .nested
            .push((line(item.span()), format!("{} `{name}`", kind.named())));
    }

    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.scoped(|walk| {
            walk.bind_inputs(&node.sig);
            visit::visit_item_fn(walk, node);
        });
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.scoped(|walk| {
            walk.bind_inputs(&node.sig);
            visit::visit_impl_item_fn(walk, node);
        });
    }

    fn visit_block(&mut self, node: &'ast syn::Block) {
        self.scoped(|walk| {
            for stmt in &node.stmts {
                match stmt {
                    syn::Stmt::Local(local) => {
                        for attr in &local.attrs {
                            walk.visit_attribute(attr);
                        }
                        let named = match &local.pat {
                            Pat::Ident(ident) if ident.subpat.is_none() => Some(&ident.ident),
                            _ => None,
                        };
                        let mut closure = false;
                        if let Some(init) = &local.init {
                            let value = stripped(walk, &init.expr);
                            match (value, named, &init.diverge) {
                                (Expr::Closure(c), Some(_), None) => {
                                    walk.visit_expr_closure(c);
                                    closure = true;
                                }
                                _ => walk.visit_expr(value),
                            }
                            if let Some((_, diverge)) = &init.diverge {
                                walk.visit_expr(diverge);
                            }
                        }
                        walk.visit_pat(&local.pat);
                        walk.bind(&local.pat);
                        if let (true, Some(name)) = (closure, named) {
                            walk.bind_name(&name.to_string(), true);
                        }
                    }
                    other => walk.visit_stmt(other),
                }
            }
        });
    }

    fn visit_expr_closure(&mut self, node: &'ast syn::ExprClosure) {
        self.scoped(|walk| {
            for input in &node.inputs {
                walk.bind(input);
            }
            visit::visit_expr_closure(walk, node);
        });
    }

    fn visit_arm(&mut self, node: &'ast syn::Arm) {
        self.scoped(|walk| {
            walk.bind(&node.pat);
            visit::visit_arm(walk, node);
        });
    }

    fn visit_expr_for_loop(&mut self, node: &'ast syn::ExprForLoop) {
        for attr in &node.attrs {
            self.visit_attribute(attr);
        }
        self.visit_expr(&node.expr);
        self.scoped(|walk| {
            walk.visit_pat(&node.pat);
            walk.bind(&node.pat);
            walk.visit_block(&node.body);
        });
    }

    fn visit_expr_if(&mut self, node: &'ast syn::ExprIf) {
        for attr in &node.attrs {
            self.visit_attribute(attr);
        }
        self.scoped(|walk| {
            walk.visit_expr(&node.cond);
            walk.visit_block(&node.then_branch);
        });
        if let Some((_, other)) = &node.else_branch {
            self.visit_expr(other);
        }
    }

    fn visit_expr_while(&mut self, node: &'ast syn::ExprWhile) {
        for attr in &node.attrs {
            self.visit_attribute(attr);
        }
        self.scoped(|walk| {
            walk.visit_expr(&node.cond);
            walk.visit_block(&node.body);
        });
    }

    fn visit_expr_let(&mut self, node: &'ast syn::ExprLet) {
        for attr in &node.attrs {
            self.visit_attribute(attr);
        }
        self.visit_expr(&node.expr);
        self.visit_pat(&node.pat);
        self.bind(&node.pat);
    }

    fn visit_expr_path(&mut self, node: &'ast syn::ExprPath) {
        for attr in &node.attrs {
            self.visit_attribute(attr);
        }
        match &node.qself {
            Some(qself) => {
                self.visit_type(&qself.ty);
                self.seen.paths.push(Named::qualified(&node.path, node));
            }
            None => {
                let local = match (node.path.leading_colon, node.path.segments.len()) {
                    (None, 1) => {
                        let segment = &node.path.segments[0];
                        segment.arguments.is_none() && self.bound(&segment.ident.to_string())
                    }
                    _ => false,
                };
                if !local {
                    self.seen.paths.push(Named::of(&node.path));
                }
            }
        }
        visit::visit_path(self, &node.path);
    }

    fn visit_type_path(&mut self, node: &'ast syn::TypePath) {
        match &node.qself {
            Some(qself) => {
                self.visit_type(&qself.ty);
                self.seen.paths.push(Named::qualified(&node.path, node));
            }
            None => self.seen.paths.push(Named::of(&node.path)),
        }
        visit::visit_path(self, &node.path);
    }

    fn visit_expr_struct(&mut self, node: &'ast syn::ExprStruct) {
        match &node.qself {
            Some(_) => self
                .seen
                .paths
                .push(Named::qualified(&node.path, &node.path)),
            None => self.seen.paths.push(Named::of(&node.path)),
        }
        visit::visit_expr_struct(self, node);
    }

    fn visit_pat_tuple_struct(&mut self, node: &'ast syn::PatTupleStruct) {
        match &node.qself {
            Some(_) => self
                .seen
                .paths
                .push(Named::qualified(&node.path, &node.path)),
            None => self.seen.paths.push(Named::of(&node.path)),
        }
        visit::visit_pat_tuple_struct(self, node);
    }

    fn visit_pat_struct(&mut self, node: &'ast syn::PatStruct) {
        match &node.qself {
            Some(_) => self
                .seen
                .paths
                .push(Named::qualified(&node.path, &node.path)),
            None => self.seen.paths.push(Named::of(&node.path)),
        }
        visit::visit_pat_struct(self, node);
    }

    fn visit_trait_bound(&mut self, node: &'ast syn::TraitBound) {
        self.seen.paths.push(Named::of(&node.path));
        visit::visit_trait_bound(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        let method = node.method.to_string();
        let caller = Table::holds(&self.table.callers, &method);
        let on_self = matches!(&*node.receiver, Expr::Path(path) if path.qself.is_none() && path.path.is_ident("self"));
        self.seen.methods.push(Method {
            line: line(node.method.span()),
            name: method,
            arguments: node.args.len(),
            on_self,
        });
        for attr in &node.attrs {
            self.visit_attribute(attr);
        }
        self.visit_expr(&node.receiver);
        if let Some(turbofish) = &node.turbofish {
            self.visit_angle_bracketed_generic_arguments(turbofish);
        }
        self.arguments_of(&node.args, caller);
    }

    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        for attr in &node.attrs {
            self.visit_attribute(attr);
        }
        let caller = self.calls_its_last(&node.func);
        self.callable(&node.func);
        self.arguments_of(&node.args, caller);
    }

    fn visit_type_array(&mut self, node: &'ast syn::TypeArray) {
        self.length(&node.len);
        visit::visit_type_array(self, node);
    }

    fn visit_expr_repeat(&mut self, node: &'ast syn::ExprRepeat) {
        self.length(&node.len);
        visit::visit_expr_repeat(self, node);
    }

    fn visit_expr(&mut self, expr: &'ast Expr) {
        match expr {
            Expr::Verbatim(tokens) => self.seen.nested.push((
                line(tokens.span()),
                "an expression the parser keeps as tokens".to_owned(),
            )),
            Expr::RawAddr(raw) => {
                self.seen
                    .addresses
                    .push((line(raw.span()), "a raw borrow (`&raw`)".to_owned()));
                visit::visit_expr(self, expr);
            }
            Expr::Cast(cast) => {
                if let Some(item) = self.cast_item(&cast.expr) {
                    self.seen.addresses.push((
                        line(cast.span()),
                        format!("a cast of the item `{item}` (no constant)"),
                    ));
                }
                visit::visit_expr(self, expr);
                let mut operand = &*cast.expr;
                while let Expr::Paren(syn::ExprParen { expr: inner, .. })
                | Expr::Group(syn::ExprGroup { expr: inner, .. }) = operand
                {
                    operand = inner;
                }
                let numeric = matches!(
                    operand,
                    Expr::Lit(_)
                        | Expr::Path(_)
                        | Expr::Field(_)
                        | Expr::Index(_)
                        | Expr::MethodCall(_)
                        | Expr::Binary(_)
                        | Expr::Unary(_)
                        | Expr::Cast(_)
                );
                if !numeric && integer_target(&cast.ty) {
                    self.seen.casts.push((
                        line(cast.span()),
                        format!(
                            "a cast to `{}` of `{}`, which is no local, literal, constant, field, index, method call's result, arithmetic or cast",
                            written(&cast.ty),
                            written(&cast.expr)
                        ),
                    ));
                }
            }
            Expr::Path(path) => {
                self.value_path(path);
                visit::visit_expr(self, expr);
            }
            Expr::Closure(closure) => {
                self.seen.callables.push((
                    line(closure.span()),
                    format!(
                        "the region holds a closure that is neither called nor bound by a `let` to one name; {ONLY_CALLED}"
                    ),
                ));
                visit::visit_expr(self, expr);
            }
            _ => visit::visit_expr(self, expr),
        }
    }

    fn visit_type(&mut self, ty: &'ast syn::Type) {
        match ty {
            syn::Type::Verbatim(tokens) => self.seen.nested.push((
                line(tokens.span()),
                "a type the parser keeps as tokens".to_owned(),
            )),
            syn::Type::Ptr(ptr) => {
                self.seen
                    .addresses
                    .push((line(ptr.span()), "a raw pointer type".to_owned()));
                visit::visit_type(self, ty);
            }
            syn::Type::BareFn(bare) => {
                self.seen
                    .addresses
                    .push((line(bare.span()), "a function pointer type".to_owned()));
                visit::visit_type(self, ty);
            }
            _ => visit::visit_type(self, ty),
        }
    }

    fn visit_expr_field(&mut self, node: &'ast syn::ExprField) {
        if let syn::Member::Named(ident) = &node.member {
            self.seen
                .fields
                .push((line(ident.span()), ident.to_string()));
        }
        visit::visit_expr_field(self, node);
    }

    fn visit_field_value(&mut self, node: &'ast syn::FieldValue) {
        if let syn::Member::Named(ident) = &node.member {
            self.seen
                .fields
                .push((line(ident.span()), ident.to_string()));
        }
        visit::visit_field_value(self, node);
    }

    fn visit_field_pat(&mut self, node: &'ast syn::FieldPat) {
        if let syn::Member::Named(ident) = &node.member {
            self.seen
                .fields
                .push((line(ident.span()), ident.to_string()));
        }
        visit::visit_field_pat(self, node);
    }

    fn visit_pat(&mut self, pat: &'ast Pat) {
        if let Pat::Path(path) = pat
            && path.qself.is_none()
        {
            self.seen.patterns.push(Named::of(&path.path));
        }
        match pat {
            Pat::Verbatim(tokens) => self.seen.nested.push((
                line(tokens.span()),
                "a pattern the parser keeps as tokens".to_owned(),
            )),
            _ => visit::visit_pat(self, pat),
        }
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        let named = Named::of(&mac.path);
        let form = named.path.as_ref().and_then(|p| self.table.macro_form(p));
        self.seen.macros.push(named);
        let mut stack = vec![mac.tokens.clone().into_iter()];
        while let Some(top) = stack.last_mut() {
            match top.next() {
                Some(proc_macro2::TokenTree::Ident(ident)) => {
                    let text = ident.to_string();
                    let text = text.strip_prefix("r#").map(str::to_owned).unwrap_or(text);
                    self.seen.macro_words.push((line(ident.span()), text));
                }
                Some(proc_macro2::TokenTree::Group(group)) => {
                    stack.push(group.stream().into_iter())
                }
                Some(_) => {}
                None => {
                    stack.pop();
                }
            }
        }
        if let Some(form) = form {
            self.arguments(mac, form);
        }
    }

    fn visit_attribute(&mut self, attr: &'ast syn::Attribute) {
        self.seen.attributes.push(Named::of(attr.path()));
        let lint = attr.path().is_ident("allow") || attr.path().is_ident("expect");
        if lint {
            let parsed = attr.parse_args_with(Punctuated::<syn::Path, Token![,]>::parse_terminated);
            match parsed {
                Ok(paths) => self.seen.lints.extend(paths.iter().map(Named::of)),
                Err(_) => self.seen.lints.push(Named::qualified(attr.path(), attr)),
            }
        }
    }
}
