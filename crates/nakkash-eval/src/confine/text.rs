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
//!    every other item, a helper, is private and has no type or const
//!    parameter and no `impl Trait` argument (a generic function may
//!    instantiate itself without end); a generic own item is not called as
//!    a method.
//! 4. **Names.** No identifier anywhere in its tokens, attributes and macro
//!    arguments included, is in [`Table::refused`].
//! 5. **Macros.** Every macro it invokes is in [`Table::macros`], its
//!    arguments read in the macro's form, and no macro's arguments hold a
//!    word of [`Table::in_macros`].
//! 6. **Attributes.** Every attribute it carries is in
//!    [`Table::attributes`]; `allow` and `expect` name only the lints of
//!    [`Table::lints`]' tools.
//! 7. **Lengths.** Every array length and repeat count is an integer
//!    literal of at most [`Table::length_cap`].
//! 8. **Addresses.** No raw borrow, raw pointer or function pointer type,
//!    no `as` cast of an item that is no constant (SCREAMING_CASE, and no
//!    function of the region), no call whose method name or path's last
//!    segment is in [`Table::methods`] (`as_ptr`, `into_raw`, `leak`, …),
//!    and no `as` cast to a type other than `f32` or `f64` (to which no
//!    function casts) of anything but a local, a literal, a constant, a
//!    field, an index, a method call's result, arithmetic or another cast:
//!    a call, a block, an `if` or a `match` could have a function's type.
//!    An address differs between runs.
//! 9. **Fields.** Every named field it reads or writes is one the base
//!    region uses ([`Reach::fields`]); a tuple index is always allowed.
//! 10. **Paths.** Every path it names that no local binding names (the
//!     scopes are the compiler's, as `walk.rs` reads them) is a helper of the
//!     region, a name of [`Table::prelude`] the base's module does not bind
//!     (alone, or as the head of two segments), a helper through `Self` in
//!     an impl, a root of [`Table::roots`] followed by a path of
//!     [`Table::standard`], or a path the base region itself names
//!     ([`Vocabulary`]). So a region reaches only what the base region
//!     reaches, the standard library's pure parts and its own code.
//! 11. **Methods.** Every method it calls is one the base region calls
//!     ([`Reach::methods`]), one of its own helpers or its own item called
//!     on `self` in an impl, or one of [`Table::pure`] (or with a name of
//!     [`Table::prefixes`]), with the count of arguments
//!     [`Table::arities`] gives it, if any. So no method writes through a
//!     shared reference (`set`, `get_or_init`, `borrow_mut`, `lock`) or
//!     acts outside (`spawn`).
//! 12. **Callables.** A function, a constructor or a closure is only
//!     called: as a call's callee, or as the last argument of one of
//!     [`Table::callers`] (`p.map(f32::to_bits)`); a closure may also be
//!     the value of a `let` binding one name, and that local is held to the
//!     same. So none becomes a value, which a cast or the coercion of two
//!     closures to one function pointer (`if c { a } else { b } as usize`)
//!     would turn into an address, and the casts check 8 allows (a local, a
//!     method call's result) never hold one.
//! 13. **Units.** A CamelCase path written as a value is a unit value of
//!     [`Table::units`] (`None`), or one the base region writes as a
//!     pattern of its own (`Edges::Repeat =>`, which no constructor can be)
//!     or as a value ([`Reach::units`]).
//!
//! What a format string's `{name}` reads is a local or a constant in
//! scope, only formatted, and only on a path that panics. Two residuals
//! need types this check does not have: a method of the table's name on a
//! type of the base's own crates is that type's, not the standard
//! library's, and a function, constant or field the base reaches whose
//! type is a function pointer would cast to its address; neither is in the
//! regions D98 names.

use std::collections::BTreeSet;
use std::str::FromStr;

use proc_macro2::{Spacing, TokenStream, TokenTree};
use quote::ToTokens;
use serde::Serialize;
use syn::parse::{ParseStream, Parser};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{ImplItem, Item, Visibility};

use super::table::{RegionKind, SimplePath, Table};
use super::walk::{Method, Named, Walk, line};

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
    /// The paths it names that no local binding names: what it reaches.
    pub reaches: Reach,
}

/// The paths a region's text names that no local binding of it names, by
/// their identifiers and as written (a qualified path, `<T as Tr>::f`, by
/// its text alone).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reach {
    /// By identifiers.
    pub paths: BTreeSet<SimplePath>,
    /// As written, spaces left out.
    pub written: BTreeSet<String>,
    /// The named fields it reads or writes.
    pub fields: BTreeSet<String>,
    /// The methods it calls, by name.
    pub methods: BTreeSet<String>,
    /// The CamelCase paths it writes as values or as patterns of their own:
    /// its unit values.
    pub units: BTreeSet<String>,
}

/// What a candidate's region may name beyond its locals, its helpers, the
/// prelude and the standard paths: what the base region reaches, and the
/// names the base may bind where the region stands, which the prelude's
/// names then are not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Vocabulary {
    /// What the base region reaches.
    pub base: Reach,
    /// The names the base's code may bind in the region's module: its own
    /// items' and imports', or every name the base declares when the module
    /// imports with `*`.
    pub bound: BTreeSet<String>,
}

/// `text`, a region standing `within` a module or an impl whose own item
/// is named `own`, held to `table`. Its paths are held to `vocabulary`;
/// without one (the base's own text), to what the text itself reaches.
///
/// # Errors
/// A [`Refusal`] from the first check that fails, in the module's order.
pub fn check(
    text: &str,
    within: Within,
    own: &str,
    table: &Table,
    vocabulary: Option<&Vocabulary>,
) -> Result<Read, Refusal> {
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
    let functions = (items.iter())
        .map(Parsed::held)
        .filter(|one| one.kind != RegionKind::Const)
        .map(|one| one.name)
        .collect();
    let mut walk = Walk::new(table, functions);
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
        item.visit(&mut walk);
        held.push((one, item.private(), item.generic()));
    }
    let seen = walk.seen;
    if let Some((line, what)) = seen.nested.first() {
        return Err(Refusal::at(
            *line,
            format!("the region holds {what} inside a body, which may act outside it"),
        ));
    }
    let (own_held, helpers, own_generic) = own_and_helpers(held, own)?;
    if own_generic && let Some(Method { line, .. }) = seen.methods.iter().find(|m| m.name == own) {
        return Err(Refusal::at(
            *line,
            format!(
                "the region calls the generic `{own}` as a method, which could instantiate it without end"
            ),
        ));
    }
    if let Some(word) = words.iter().find(|word| table.refuses(&word.text)) {
        return Err(Refusal::at(
            word.line,
            format!("the region names `{}`, which no region may name", word.text),
        ));
    }
    if let Some(mac) = (seen.macros.iter()).find(|mac| !mac.in_list(table.macros.keys())) {
        return Err(Refusal::at(
            mac.line,
            format!(
                "the region invokes `{}!`, which is not a macro a region may invoke",
                mac.written
            ),
        ));
    }
    if let Some((mac, why)) = seen.unparsed.first() {
        return Err(Refusal::at(
            mac.line,
            format!(
                "the arguments of `{}!` do not read in its form: {why}",
                mac.written
            ),
        ));
    }
    if let Some((line, word)) =
        (seen.macro_words.iter()).find(|(_, word)| table.refuses_in_macros(word))
    {
        return Err(Refusal::at(
            *line,
            format!(
                "a macro's arguments hold `{word}`, which would write an item the evaluator cannot see"
            ),
        ));
    }
    if let Some(attr) = (seen.attributes.iter()).find(|attr| !attr.in_list(table.attributes.iter()))
    {
        return Err(Refusal::at(
            attr.line,
            format!(
                "the region carries `#[{}]`, which is not an attribute a region may carry",
                attr.written
            ),
        ));
    }
    let tool = |lint: &Named| {
        (lint.path.as_ref()).is_some_and(|path| match path.segments() {
            [tool, _, ..] => Table::holds(&table.lints, tool),
            _ => false,
        })
    };
    if let Some(lint) = seen.lints.iter().find(|lint| !tool(lint)) {
        return Err(Refusal::at(
            lint.line,
            format!(
                "the region allows or expects the lint `{}`; only the lints of {} may be",
                lint.written,
                words_list(&table.lints)
            ),
        ));
    }
    let cap = table.length_cap;
    if let Some((line, written, _)) =
        (seen.lengths.iter()).find(|(_, _, value)| value.is_none_or(|v| v > cap))
    {
        return Err(Refusal::at(
            *line,
            format!("the length `{written}` is not an integer literal of at most {cap}"),
        ));
    }
    if let Some((line, what)) = seen.addresses.first() {
        return Err(Refusal::at(
            *line,
            format!("the region holds {what}, which can take or turn into an address"),
        ));
    }
    let mut called = (seen.methods.iter().map(|m| (m.line, m.name.as_str()))).chain(
        (seen.paths.iter()).filter_map(|named| {
            let last = named.path.as_ref()?.segments().last()?;
            Some((named.line, last.as_str()))
        }),
    );
    if let Some((line, method)) = called.find(|(_, m)| Table::holds(&table.methods, m)) {
        return Err(Refusal::at(
            line,
            format!("the region calls `{method}`, which can take or turn into an address"),
        ));
    }
    if let Some((line, what)) = seen.casts.first() {
        return Err(Refusal::at(
            *line,
            format!(
                "the region holds {what}: its type could be a function's, which can turn into an address"
            ),
        ));
    }
    let reaches = Reach {
        paths: seen.paths.iter().filter_map(|p| p.path.clone()).collect(),
        written: seen.paths.iter().map(|p| p.written.clone()).collect(),
        fields: seen.fields.iter().map(|(_, f)| f.clone()).collect(),
        methods: seen.methods.iter().map(|m| m.name.clone()).collect(),
        units: (seen.units.iter().chain(&seen.patterns))
            .map(unit_key)
            .collect(),
    };
    let own_vocabulary;
    let vocabulary = match vocabulary {
        Some(vocabulary) => vocabulary,
        None => {
            own_vocabulary = Vocabulary {
                base: reaches.clone(),
                bound: BTreeSet::new(),
            };
            &own_vocabulary
        }
    };
    if let Some((line, field)) =
        (seen.fields.iter()).find(|(_, f)| !vocabulary.base.fields.contains(f))
    {
        return Err(Refusal::at(
            *line,
            format!("the region uses the field `{field}`, which the base region does not use"),
        ));
    }
    let helper_names: BTreeSet<&str> = helpers.iter().map(|h| h.name.as_str()).collect();
    if let Some(path) =
        (seen.paths.iter()).find(|path| !reachable(path, &helper_names, within, vocabulary, table))
    {
        return Err(Refusal::at(
            path.line,
            format!(
                "the region names `{}`, which is no local, no helper of the region, not the prelude's, no allowed standard path and not named by the base region",
                path.written
            ),
        ));
    }
    let own_method = |m: &Method| {
        m.on_self
            && within == Within::Impl
            && (m.name == own || helper_names.contains(m.name.as_str()))
    };
    let method = |m: &Method| match vocabulary.base.methods.contains(&m.name) || own_method(m) {
        true => None,
        false => table.refuses_method(&m.name, m.arguments),
    };
    if let Some((line, why)) =
        (seen.methods.iter()).find_map(|m| method(m).map(|why| (m.line, why)))
    {
        return Err(Refusal::at(line, why));
    }
    if let Some((line, why)) = seen.callables.first() {
        return Err(Refusal::at(*line, why.clone()));
    }
    let unit = |named: &Named| {
        let single = named.path.as_ref().and_then(|p| p.single());
        single.is_some_and(|name| Table::holds(&table.units, name))
            || vocabulary.base.units.contains(&unit_key(named))
    };
    if let Some(named) = seen.units.iter().find(|named| !unit(named)) {
        return Err(Refusal::at(
            named.line,
            format!(
                "the region writes `{}` as a value, which is no local, no constant and no unit value the base region writes or the table lists; {}",
                named.written, "a constructor's value can turn into an address"
            ),
        ));
    }
    Ok(Read {
        own: own_held,
        helpers,
        reaches,
    })
}

/// How a unit value is held: by its identifiers, generic arguments left
/// out, or as written.
fn unit_key(named: &Named) -> String {
    match &named.path {
        Some(path) => path.to_string(),
        None => named.written.clone(),
    }
}

/// `words` as a list for people: `` `clippy` ``.
fn words_list(words: &[super::table::Word]) -> String {
    (words.iter())
        .map(|w| format!("`{}`", w.as_str()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Whether the region may name `path`: the base region names it; it is a
/// helper, or the prelude's (alone, or as the head of two segments), or a
/// helper of an impl region through `Self`; or it starts with a root and
/// goes on with a standard path.
fn reachable(
    path: &Named,
    helpers: &BTreeSet<&str>,
    within: Within,
    vocabulary: &Vocabulary,
    table: &Table,
) -> bool {
    if vocabulary.base.written.contains(&path.written) {
        return true;
    }
    let Some(simple) = &path.path else {
        return false;
    };
    if vocabulary.base.paths.contains(simple) {
        return true;
    }
    let prelude =
        |name: &str| Table::holds(&table.prelude, name) && !vocabulary.bound.contains(name);
    match simple.segments() {
        [one] => helpers.contains(one.as_str()) || prelude(one),
        [this, helper] if this == "Self" && within == Within::Impl => {
            helpers.contains(helper.as_str())
        }
        [head, _] if prelude(head) => true,
        [root, rest @ ..] if Table::holds(&table.roots, root) => {
            (table.standard.iter()).any(|standard| rest.starts_with(standard.segments()))
        }
        _ => false,
    }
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
pub(super) fn item_kind(item: &Item) -> (RegionKind, String) {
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

    /// Whether it has type or const parameters, or takes `impl Trait`
    /// arguments: a generic function may instantiate itself without end.
    fn generic(&self) -> bool {
        let (generics, sig) = match self {
            Parsed::Module(item) => match &**item {
                Item::Fn(f) => (&f.sig.generics, Some(&f.sig)),
                Item::Const(c) => (&c.generics, None),
                _ => return false,
            },
            Parsed::Impl(item) => match &**item {
                ImplItem::Fn(f) => (&f.sig.generics, Some(&f.sig)),
                ImplItem::Const(c) => (&c.generics, None),
                _ => return false,
            },
        };
        let parameters =
            (generics.params.iter()).any(|p| !matches!(p, syn::GenericParam::Lifetime(_)));
        /// Finds an `impl Trait` type.
        struct ImplTrait(bool);
        impl<'ast> Visit<'ast> for ImplTrait {
            fn visit_type_impl_trait(&mut self, _: &'ast syn::TypeImplTrait) {
                self.0 = true;
            }
        }
        let mut found = ImplTrait(false);
        for input in sig.iter().flat_map(|sig| sig.inputs.iter()) {
            found.visit_fn_arg(input);
        }
        parameters || found.0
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
    fn visit(&self, seen: &mut Walk<'_>) {
        match self {
            Parsed::Module(item) => visit::visit_item(seen, item),
            Parsed::Impl(item) => visit::visit_impl_item(seen, item),
        }
    }
}

/// The region's own item, its helpers, and whether the own item is
/// generic, from what it holds, each with whether it is private and
/// generic.
fn own_and_helpers(
    held: Vec<(Held, bool, bool)>,
    own: &str,
) -> Result<(Held, Vec<Held>, bool), Refusal> {
    let mut mine = None;
    let mut helpers = Vec::new();
    for (one, private, generic) in held {
        match (one.name == own, &mine) {
            (true, Some(_)) => {
                return Err(Refusal::at(
                    one.line,
                    format!("the region holds `{own}` twice"),
                ));
            }
            (true, None) => mine = Some((one, generic)),
            (false, _) => helpers.push((one, private, generic)),
        }
    }
    let Some((own, own_generic)) = mine else {
        return Err(Refusal {
            reason: format!("the region no longer holds its item `{own}`"),
            line: None,
        });
    };
    if let Some((helper, _, _)) = helpers.iter().find(|(_, private, _)| !private) {
        return Err(Refusal::at(
            helper.line,
            format!(
                "the helper `{}` is not private, so code outside the region could call it",
                helper.name
            ),
        ));
    }
    if let Some((helper, _, _)) = helpers.iter().find(|(_, _, generic)| *generic) {
        return Err(Refusal::at(
            helper.line,
            format!(
                "the helper `{}` has type or const parameters or `impl Trait` arguments, so it could instantiate itself without end",
                helper.name
            ),
        ));
    }
    Ok((
        own,
        helpers.into_iter().map(|(helper, _, _)| helper).collect(),
        own_generic,
    ))
}

#[cfg(test)]
#[path = "../../tests/unit/confine/text.rs"]
mod tests;
