//! A region's text, read on its own and held to the [`Table`]: the checks
//! that need nothing but the text, in order, the first that fails refusing
//! it.
//!
//! 1. **Characters.** No control or invisible character ([`INVISIBLE`]):
//!    a bidirectional override or a zero-width space can make the text read
//!    otherwise than it compiles. It ends at a line's end, so a trailing
//!    `//` cannot comment out the line after it.
//! 2. **Lexing.** The text lexes as a [`TokenStream`] on its own, so its
//!    delimiters balance and no comment or string runs past it; its
//!    identifiers are ASCII.
//! 3. **Parsing.** It parses as items of the place it stands in (a module's
//!    or an impl's), each of a kind [`Table::kinds`] lists; nothing inside
//!    them is an item (B4R-3: an item in a body may act outside it) or
//!    syntax kept as tokens; it holds its own item once, under its name;
//!    every other item, a helper, is private.
//! 4. **Names.** No identifier anywhere in its tokens, attributes and macro
//!    arguments included, is in [`Table::refused`].
//! 5. **Macros.** Every macro it invokes is in [`Table::macros`], and no
//!    macro's arguments hold a word of [`Table::in_macros`], which would
//!    write items.
//! 6. **Attributes.** Every attribute it carries is in
//!    [`Table::attributes`].

use std::str::FromStr;

use proc_macro2::{Spacing, Span, TokenStream, TokenTree};
use quote::ToTokens;
use serde::Serialize;
use syn::parse::{ParseStream, Parser};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{ImplItem, Item, Visibility};

use super::table::{RegionKind, SimplePath, Table};

/// The characters no region may hold, as inclusive ranges: controls other
/// than the tab and the line feed, and the format characters that change
/// how text reads without being seen (bidirectional controls, zero-width
/// characters, the byte order mark, tags).
pub const INVISIBLE: &[(char, char)] = &[
    ('\u{0}', '\u{8}'),
    ('\u{b}', '\u{1f}'),
    ('\u{7f}', '\u{9f}'),
    ('\u{ad}', '\u{ad}'),
    ('\u{61c}', '\u{61c}'),
    ('\u{180e}', '\u{180e}'),
    ('\u{200b}', '\u{200f}'),
    ('\u{2028}', '\u{202e}'),
    ('\u{2060}', '\u{206f}'),
    ('\u{feff}', '\u{feff}'),
    ('\u{fff9}', '\u{fffb}'),
    ('\u{e0000}', '\u{e007f}'),
];

/// Where a region stands: among a module's items or an impl's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Within {
    /// A module's items.
    Module,
    /// An impl's items.
    Impl,
}

/// Why a region's text is refused, and at which of its lines (the first
/// is 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// Why, for people.
    pub reason: String,
    /// The line of the text it is about, when one is.
    pub line: Option<u32>,
}

impl Refusal {
    /// A refusal at `line`.
    fn at(line: u32, reason: impl Into<String>) -> Refusal {
        Refusal {
            reason: reason.into(),
            line: Some(line),
        }
    }
}

/// One item a region's text holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    /// Its name.
    pub name: String,
    /// Its kind.
    pub kind: RegionKind,
    /// Its visibility and signature (a const's type) spelled as tokens:
    /// what its callers see.
    pub signature: String,
    /// Its first line in the text.
    pub line: u32,
}

/// A region's text that passed every check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    /// The region's own item.
    pub own: Held,
    /// Its other items, in order.
    pub helpers: Vec<Held>,
}

/// `text`, a region standing `within` a module or an impl whose own item
/// is named `own`, held to `table`.
///
/// # Errors
/// A [`Refusal`] from the first check that fails, in the module's order.
pub fn check(text: &str, within: Within, own: &str, table: &Table) -> Result<Read, Refusal> {
    characters(text)?;
    let tokens = TokenStream::from_str(text).map_err(|e| {
        Refusal::at(
            line(e.span()),
            format!("the region does not lex as Rust: {e}"),
        )
    })?;
    let words = words(tokens.clone());
    if let Some(word) = words.iter().find(|word| !word.text.is_ascii()) {
        return Err(Refusal::at(
            word.line,
            format!("the identifier `{}` is not ASCII", word.text),
        ));
    }
    let items = parse(tokens, within)?;
    let mut held = Vec::with_capacity(items.len());
    let mut seen = Seen::default();
    for item in &items {
        let one = item.held();
        if !table.kinds.contains(&one.kind) {
            return Err(Refusal::at(
                one.line,
                format!(
                    "the region holds {} `{}`, which is not a kind of item a region may hold",
                    one.kind.named(),
                    one.name
                ),
            ));
        }
        item.visit(&mut seen);
        held.push((one, item.private()));
    }
    if let Some((line, what)) = seen.nested.first() {
        return Err(Refusal::at(
            *line,
            format!("the region holds {what} inside a body, which may act outside it"),
        ));
    }
    let read = own_and_helpers(held, own)?;
    if let Some(word) = words.iter().find(|word| table.refuses(&word.text)) {
        return Err(Refusal::at(
            word.line,
            format!("the region names `{}`, which no region may name", word.text),
        ));
    }
    if let Some(mac) = seen.macros.iter().find(|mac| !mac.in_list(&table.macros)) {
        return Err(Refusal::at(
            mac.line,
            format!(
                "the region invokes `{}!`, which is not a macro a region may invoke",
                mac.written
            ),
        ));
    }
    if let Some(word) = (seen.macro_words.iter()).find(|word| table.refuses_in_macros(&word.text)) {
        return Err(Refusal::at(
            word.line,
            format!(
                "a macro's arguments hold `{}`, which would write an item the evaluator cannot see",
                word.text
            ),
        ));
    }
    if let Some(attr) = (seen.attributes.iter()).find(|attr| !attr.in_list(&table.attributes)) {
        return Err(Refusal::at(
            attr.line,
            format!(
                "the region carries `#[{}]`, which is not an attribute a region may carry",
                attr.written
            ),
        ));
    }
    Ok(read)
}

/// The first line of `span`.
fn line(span: Span) -> u32 {
    u32::try_from(span.start().line).unwrap_or(u32::MAX)
}

/// Check 1: no invisible character, and an end at a line's end.
fn characters(text: &str) -> Result<(), Refusal> {
    let mut at = 1;
    for c in text.chars() {
        if INVISIBLE
            .iter()
            .any(|(low, high)| (*low..=*high).contains(&c))
        {
            return Err(Refusal::at(
                at,
                format!(
                    "the region holds the invisible character U+{:04X}",
                    u32::from(c)
                ),
            ));
        }
        at += u32::from(c == '\n');
    }
    match text.ends_with('\n') {
        true => Ok(()),
        false => Err(Refusal::at(
            at,
            "the region does not end at a line's end, so it would run into the line after it",
        )),
    }
}

/// One identifier of a token stream, a keyword or not, without the `r#` of
/// a raw one, and its line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Word {
    /// The identifier.
    text: String,
    /// Its line.
    line: u32,
}

/// Every identifier in `tokens`, in groups too, but for the names of
/// lifetimes (`'static`), which are no identifiers.
fn words(tokens: TokenStream) -> Vec<Word> {
    let mut words = Vec::new();
    let mut stack = vec![tokens.into_iter()];
    let mut lifetime = false;
    while let Some(top) = stack.last_mut() {
        let Some(tree) = top.next() else {
            stack.pop();
            continue;
        };
        let quote = matches!(&tree, TokenTree::Punct(p) if p.as_char() == '\'' && p.spacing() == Spacing::Joint);
        match tree {
            TokenTree::Ident(ident) if !lifetime => {
                let text = ident.to_string();
                let text = text.strip_prefix("r#").map(str::to_owned).unwrap_or(text);
                words.push(Word {
                    text,
                    line: line(ident.span()),
                });
            }
            TokenTree::Group(group) => stack.push(group.stream().into_iter()),
            _ => {}
        }
        lifetime = quote;
    }
    words
}

/// An item of a module or of an impl.
enum Parsed {
    /// A module's.
    Module(Box<Item>),
    /// An impl's.
    Impl(Box<ImplItem>),
}

/// Check 3's parse: `tokens` as items of the place they stand in.
fn parse(tokens: TokenStream, within: Within) -> Result<Vec<Parsed>, Refusal> {
    let parsed = match within {
        Within::Module => (|input: ParseStream| {
            let mut items = Vec::new();
            while !input.is_empty() {
                items.push(Parsed::Module(Box::new(input.parse()?)));
            }
            Ok(items)
        })
        .parse2(tokens),
        Within::Impl => (|input: ParseStream| {
            let mut items = Vec::new();
            while !input.is_empty() {
                items.push(Parsed::Impl(Box::new(input.parse()?)));
            }
            Ok(items)
        })
        .parse2(tokens),
    };
    parsed.map_err(|e| {
        Refusal::at(
            line(e.span()),
            format!("the region does not parse as items: {e}"),
        )
    })
}

/// The kind of a function whose signature is `sig`.
fn fn_kind(sig: &syn::Signature) -> RegionKind {
    match (sig.constness, sig.asyncness) {
        (Some(_), _) => RegionKind::ConstFn,
        (None, Some(_)) => RegionKind::AsyncFn,
        (None, None) => RegionKind::Fn,
    }
}

/// `tokens` spelled without spaces, as a path reads.
fn path_text(tokens: &impl ToTokens) -> String {
    tokens.to_token_stream().to_string().replace(' ', "")
}

/// The kind and name of a module's item.
fn item_kind(item: &Item) -> (RegionKind, String) {
    let named = |ident: &syn::Ident| ident.to_string();
    match item {
        Item::Fn(f) => (fn_kind(&f.sig), named(&f.sig.ident)),
        Item::Const(c) => (RegionKind::Const, named(&c.ident)),
        Item::Static(s) => (RegionKind::Static, named(&s.ident)),
        Item::Struct(s) => (RegionKind::Struct, named(&s.ident)),
        Item::Enum(e) => (RegionKind::Enum, named(&e.ident)),
        Item::Union(u) => (RegionKind::Union, named(&u.ident)),
        Item::Type(t) => (RegionKind::Type, named(&t.ident)),
        Item::Trait(t) => (RegionKind::Trait, named(&t.ident)),
        Item::TraitAlias(t) => (RegionKind::TraitAlias, named(&t.ident)),
        Item::Impl(i) => (RegionKind::Impl, path_text(&i.self_ty)),
        Item::Use(u) => (RegionKind::Use, path_text(&u.tree)),
        Item::Mod(m) => (RegionKind::Mod, named(&m.ident)),
        Item::Macro(m) => (RegionKind::Macro, format!("{}!", path_text(&m.mac.path))),
        Item::ExternCrate(e) => (RegionKind::ExternCrate, named(&e.ident)),
        Item::ForeignMod(_) => (RegionKind::Foreign, "extern".to_owned()),
        _ => (RegionKind::Other, item.to_token_stream().to_string()),
    }
}

/// The kind and name of an impl's item.
fn impl_item_kind(item: &ImplItem) -> (RegionKind, String) {
    match item {
        ImplItem::Fn(f) => (fn_kind(&f.sig), f.sig.ident.to_string()),
        ImplItem::Const(c) => (RegionKind::Const, c.ident.to_string()),
        ImplItem::Type(t) => (RegionKind::Type, t.ident.to_string()),
        ImplItem::Macro(m) => (RegionKind::Macro, format!("{}!", path_text(&m.mac.path))),
        _ => (RegionKind::Other, item.to_token_stream().to_string()),
    }
}

/// What callers see of a function: its visibility and signature.
fn fn_signature(vis: &Visibility, sig: &syn::Signature) -> String {
    quote::quote!(#vis #sig).to_string()
}

/// What users see of a const: its visibility, name, generics and type.
fn const_signature(
    vis: &Visibility,
    ident: &syn::Ident,
    generics: &syn::Generics,
    ty: &syn::Type,
) -> String {
    quote::quote!(#vis const #ident #generics : #ty).to_string()
}

impl Parsed {
    /// What the item is, as [`Held`] says.
    fn held(&self) -> Held {
        let ((kind, name), signature) = match self {
            Parsed::Module(item) => (
                item_kind(item),
                match &**item {
                    Item::Fn(f) => fn_signature(&f.vis, &f.sig),
                    Item::Const(c) => const_signature(&c.vis, &c.ident, &c.generics, &c.ty),
                    _ => String::new(),
                },
            ),
            Parsed::Impl(item) => (
                impl_item_kind(item),
                match &**item {
                    ImplItem::Fn(f) => fn_signature(&f.vis, &f.sig),
                    ImplItem::Const(c) => const_signature(&c.vis, &c.ident, &c.generics, &c.ty),
                    _ => String::new(),
                },
            ),
        };
        let span = match self {
            Parsed::Module(item) => item.span(),
            Parsed::Impl(item) => item.span(),
        };
        Held {
            name,
            kind,
            signature,
            line: line(span),
        }
    }

    /// Whether it is private: no `pub` of any reach.
    fn private(&self) -> bool {
        let vis = match self {
            Parsed::Module(item) => match &**item {
                Item::Fn(f) => &f.vis,
                Item::Const(c) => &c.vis,
                _ => return false,
            },
            Parsed::Impl(item) => match &**item {
                ImplItem::Fn(f) => &f.vis,
                ImplItem::Const(c) => &c.vis,
                _ => return false,
            },
        };
        matches!(vis, Visibility::Inherited)
    }

    /// Walks what is inside it, not counting itself as nested.
    fn visit(&self, seen: &mut Seen) {
        match self {
            Parsed::Module(item) => visit::visit_item(seen, item),
            Parsed::Impl(item) => visit::visit_impl_item(seen, item),
        }
    }
}

/// The region's own item and its helpers, from what it holds, each with
/// whether it is private.
fn own_and_helpers(held: Vec<(Held, bool)>, own: &str) -> Result<Read, Refusal> {
    let mut mine = None;
    let mut helpers = Vec::new();
    for (one, private) in held {
        match (one.name == own, &mine) {
            (true, Some(_)) => {
                return Err(Refusal::at(
                    one.line,
                    format!("the region holds `{own}` twice"),
                ));
            }
            (true, None) => mine = Some(one),
            (false, _) => helpers.push((one, private)),
        }
    }
    let Some(own) = mine else {
        return Err(Refusal {
            reason: format!("the region no longer holds its item `{own}`"),
            line: None,
        });
    };
    if let Some((helper, _)) = helpers.iter().find(|(_, private)| !private) {
        return Err(Refusal::at(
            helper.line,
            format!(
                "the helper `{}` is not private, so code outside the region could call it",
                helper.name
            ),
        ));
    }
    Ok(Read {
        own,
        helpers: helpers.into_iter().map(|(helper, _)| helper).collect(),
    })
}

/// What a walk inside a region's items saw.
#[derive(Debug, Default)]
struct Seen {
    /// Items inside bodies, and syntax kept as tokens, with their lines.
    nested: Vec<(u32, String)>,
    /// Macro invocations, by path.
    macros: Vec<Named>,
    /// The identifiers of every macro invocation's arguments.
    macro_words: Vec<Word>,
    /// Attributes, by path.
    attributes: Vec<Named>,
}

/// A macro's or an attribute's path as a table names it (none when it has
/// a leading `::` or generic arguments, which no entry spells), and as it
/// is written.
#[derive(Debug, Clone)]
struct Named {
    /// Its line.
    line: u32,
    /// The path, when it is a simple one.
    path: Option<SimplePath>,
    /// The path as written.
    written: String,
}

impl Named {
    /// `path`, named.
    fn of(path: &syn::Path) -> Named {
        Named {
            line: line(path.span()),
            path: SimplePath::of(path),
            written: path.to_token_stream().to_string().replace(' ', ""),
        }
    }

    /// Whether `allowed` lists it.
    fn in_list(&self, allowed: &[SimplePath]) -> bool {
        self.path
            .as_ref()
            .is_some_and(|path| allowed.contains(path))
    }
}

impl<'ast> Visit<'ast> for Seen {
    fn visit_item(&mut self, item: &'ast Item) {
        let (kind, name) = item_kind(item);
        self.nested
            .push((line(item.span()), format!("{} `{name}`", kind.named())));
    }

    fn visit_expr(&mut self, expr: &'ast syn::Expr) {
        match expr {
            syn::Expr::Verbatim(tokens) => self.nested.push((
                line(tokens.span()),
                "an expression the parser keeps as tokens".to_owned(),
            )),
            _ => visit::visit_expr(self, expr),
        }
    }

    fn visit_type(&mut self, ty: &'ast syn::Type) {
        match ty {
            syn::Type::Verbatim(tokens) => self.nested.push((
                line(tokens.span()),
                "a type the parser keeps as tokens".to_owned(),
            )),
            _ => visit::visit_type(self, ty),
        }
    }

    fn visit_pat(&mut self, pat: &'ast syn::Pat) {
        match pat {
            syn::Pat::Verbatim(tokens) => self.nested.push((
                line(tokens.span()),
                "a pattern the parser keeps as tokens".to_owned(),
            )),
            _ => visit::visit_pat(self, pat),
        }
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        self.macros.push(Named::of(&mac.path));
        self.macro_words.extend(words(mac.tokens.clone()));
        visit::visit_macro(self, mac);
    }

    fn visit_attribute(&mut self, attr: &'ast syn::Attribute) {
        self.attributes.push(Named::of(attr.path()));
        visit::visit_attribute(self, attr);
    }
}

#[cfg(test)]
#[path = "../../tests/unit/confine/text.rs"]
mod tests;
