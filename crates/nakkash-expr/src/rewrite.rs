//! The source rewrite before an expression runs: arithmetic becomes calls
//! to the library's array-aware helpers, and legacy-engine sources get the
//! forms that engine accepted.

use std::ops::ControlFlow;

use boa_ast::declaration::{Declaration, VarDeclaration, Variable, VariableList};
use boa_ast::expression::literal::{Literal, LiteralKind, TemplateElement};
use boa_ast::expression::operator::Assign;
use boa_ast::expression::operator::assign::{AssignOp, AssignTarget};
use boa_ast::expression::operator::binary::{ArithmeticOp, BinaryOp};
use boa_ast::expression::operator::unary::UnaryOp;
use boa_ast::expression::{Call, Expression, Identifier, Parenthesized};
use boa_ast::function::FunctionDeclaration;
use boa_ast::scope::Scope;
use boa_ast::statement::iteration::{ForLoopInitializer, IterableLoopInitializer};
use boa_ast::statement::{Block, Catch, ErrorHandler, Finally, Try};
use boa_ast::visitor::{VisitWith, Visitor, VisitorMut};
use boa_ast::{
    LinearPosition, Position, Span, Spanned, Statement, StatementList, StatementListItem,
};
use boa_interner::{Interner, Sym, ToIndentedString, ToInternedString};
use boa_parser::{Parser, Source};
use nakkash_format::{Diagnostic, Kind, Result};

use crate::Dialect;

/// A source ready to compile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rewritten {
    /// The source with every arithmetic operator a helper call.
    pub source: String,
    /// The legacy forms that were repaired, as messages.
    pub repairs: Vec<String>,
    /// Whether the parsed script has no statements (empty or comments only).
    pub empty: bool,
}

/// The most legacy forms repaired in one source.
const MAX_REPAIRS: usize = 64;

/// Rewrites `source` for `dialect`: `a + b` becomes `$add(a, b)`, and `-`,
/// `*`, `/`, `%`, unary minus and compound assignments likewise, so arrays
/// combine as the language says. A legacy source may also have `else` right
/// after a statement, which gets the semicolon it lacks, and `this(…)`,
/// which becomes `thisLayer(…)`.
///
/// # Errors
/// A syntax diagnostic when the source does not parse, after any repairs.
pub fn rewrite(source: &str, dialect: Dialect) -> Result<Rewritten> {
    let mut text = source.to_owned();
    let mut repairs = Vec::new();
    loop {
        let mut interner = Interner::default();
        let parsed = Parser::new(Source::from_bytes(&text))
            .parse_script(&Scope::new_global(), &mut interner);
        match parsed {
            Ok(mut script) => {
                let mut visitor = Rewrite {
                    interner: &mut interner,
                    dialect,
                };
                let _ = script.visit_with_mut(&mut visitor);
                let empty = script.statements().is_empty();
                let source =
                    if dialect == Dialect::Legacy && needs_legacy_completion(script.statements()) {
                        let slot = fresh_sym(&mut interner, "$last");
                        let mut completion = LegacyCompletion {
                            interner: &mut interner,
                            slot,
                        };
                        let _ = script.visit_with_mut(&mut completion);
                        let slot_name = interner.resolve_expect(slot).to_string();
                        format!(
                            "var {slot_name} = void 0;\n{}{slot_name};\n",
                            script.to_indented_string(&interner, 0)
                        )
                    } else {
                        script.to_indented_string(&interner, 0)
                    };
                return Ok(Rewritten {
                    source,
                    repairs,
                    empty,
                });
            }
            Err(error) => {
                let message = error.to_string();
                let repaired = (dialect == Dialect::Legacy && repairs.len() < MAX_REPAIRS)
                    .then(|| repair_else(&text, &message))
                    .flatten();
                match repaired {
                    Some((fixed, line)) => {
                        repairs.push(format!("a semicolon before `else` on line {line}"));
                        text = fixed;
                    }
                    None => {
                        return Err(Diagnostic::new(
                            Kind::Syntax,
                            format!("the expression does not parse: {message}"),
                        ));
                    }
                }
            }
        }
    }
}

/// What a call at `line` and `column` of `source` calls, as written: the
/// callee of the call whose arguments open there, which is the place the
/// engine reports when a call finds no function. `None` when `source` does
/// not parse or has no call there.
pub(crate) fn callee_at(source: &str, line: u32, column: u32) -> Option<String> {
    let mut interner = Interner::default();
    let script = Parser::new(Source::from_bytes(source))
        .parse_script(&Scope::new_global(), &mut interner)
        .ok()?;
    let mut finder = Callee {
        interner: &interner,
        line,
        column,
    };
    match script.visit_with(&mut finder) {
        ControlFlow::Break(callee) => Some(callee),
        ControlFlow::Continue(()) => None,
    }
}

/// The syntax tree visitor that finds the callee of the call at a place.
struct Callee<'i> {
    interner: &'i Interner,
    line: u32,
    column: u32,
}

impl<'ast> Visitor<'ast> for Callee<'_> {
    type BreakTy = String;

    fn visit_call(&mut self, node: &'ast Call) -> ControlFlow<String> {
        let start = node.span().start();
        if (start.line_number(), start.column_number()) == (self.line, self.column) {
            return ControlFlow::Break(node.function().to_interned_string(self.interner));
        }
        node.visit_with(self)
    }
}

/// `text` with a semicolon before the `else` the parser stopped at, when
/// that is what it reports, and the line.
fn repair_else(text: &str, message: &str) -> Option<(String, usize)> {
    if !message.contains("got 'else'") {
        return None;
    }
    let (line, column) = position(message)?;
    let start: usize = text
        .split_inclusive('\n')
        .take(line - 1)
        .map(str::len)
        .sum();
    let line_text = text[start..].split('\n').next()?;
    // Columns count characters from 1.
    let offset = line_text.char_indices().nth(column - 1).map(|(i, _)| i)?;
    let at = start + offset;
    text[at..].starts_with("else").then(|| {
        let mut fixed = text.to_owned();
        fixed.insert(at, ';');
        (fixed, line)
    })
}

/// The `line N, col M` of a parser message.
fn position(message: &str) -> Option<(usize, usize)> {
    let rest = &message[message.rfind("line ")? + 5..];
    let (line, rest) = rest.split_once(", col ")?;
    let column: String = rest.chars().take_while(char::is_ascii_digit).collect();
    Some((line.trim().parse().ok()?, column.parse().ok()?))
}

/// The syntax tree visitor that makes the rewrite.
struct Rewrite<'i> {
    interner: &'i mut Interner,
    dialect: Dialect,
}

impl Rewrite<'_> {
    /// The interned text of `sym` escaped to stand between `quote`s.
    fn escaped(&mut self, sym: boa_interner::Sym, quote: Quote) -> boa_interner::Sym {
        let text = self.interner.resolve_expect(sym).to_string();
        self.interner.get_or_intern(quote.escaped(&text).as_str())
    }

    fn call(&mut self, name: &str, args: Vec<Expression>) -> Expression {
        let span = span();
        let callee: Expression = Identifier::new(self.interner.get_or_intern(name), span).into();
        Call::new(callee, args.into(), span).into()
    }
}

/// Where rewritten nodes claim to be: they have no place in the source.
/// The quotes a printed string stands between.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Quote {
    /// `"…"`, a string literal.
    Double,
    /// `` `…` ``, the text of a template.
    Back,
}

impl Quote {
    /// The escape that writes `c` between these quotes, for the characters
    /// that cannot stand there as themselves.
    fn escape(self, c: char) -> Option<&'static str> {
        match (self, c) {
            (_, '\\') => Some("\\\\"),
            (Quote::Double, '"') => Some("\\\""),
            (Quote::Double, '\n') => Some("\\n"),
            (Quote::Double, '\r') => Some("\\r"),
            (Quote::Double, '\u{2028}') => Some("\\u2028"),
            (Quote::Double, '\u{2029}') => Some("\\u2029"),
            (Quote::Back, '`') => Some("\\`"),
            (Quote::Back, '$') => Some("\\$"),
            _ => None,
        }
    }

    /// `text` written to stand between these quotes.
    fn escaped(self, text: &str) -> String {
        text.chars()
            .fold(String::with_capacity(text.len()), |mut out, c| {
                match self.escape(c) {
                    Some(escape) => out.push_str(escape),
                    None => out.push(c),
                }
                out
            })
    }
}

fn span() -> Span {
    let start = Position::new(1, 1);
    Span::new(start, start)
}

/// Whether `list` in the legacy engine can lose a prior statement's
/// completion value under ECMAScript 6+ `UpdateEmpty(..., undefined)` rules:
/// any top-level control-flow statement, or an expression statement followed
/// later by a declaration, `var`, empty statement, or `debugger`.
fn needs_legacy_completion(list: &StatementList) -> bool {
    let mut saw_expr = false;
    for item in list.statements() {
        match item {
            StatementListItem::Statement(stmt) => match stmt.as_ref() {
                Statement::Block(_)
                | Statement::If(_)
                | Statement::DoWhileLoop(_)
                | Statement::WhileLoop(_)
                | Statement::ForLoop(_)
                | Statement::ForInLoop(_)
                | Statement::ForOfLoop(_)
                | Statement::Switch(_)
                | Statement::Try(_)
                | Statement::Labelled(_)
                | Statement::With(_) => return true,
                Statement::Expression(_) => saw_expr = true,
                Statement::Var(_) | Statement::Empty | Statement::Debugger => {
                    if saw_expr {
                        return true;
                    }
                }
                Statement::Continue(_)
                | Statement::Break(_)
                | Statement::Return(_)
                | Statement::Throw(_) => {}
            },
            StatementListItem::Declaration(_) => {
                if saw_expr {
                    return true;
                }
            }
        }
    }
    false
}

/// An identifier symbol starting with `prefix` not yet interned in
/// `interner`.
fn fresh_sym(interner: &mut Interner, prefix: &str) -> Sym {
    if interner.get(prefix).is_none() {
        return interner.get_or_intern(prefix);
    }
    let mut index = 0usize;
    loop {
        let candidate = format!("{prefix}{index}");
        if interner.get(candidate.as_str()).is_none() {
            return interner.get_or_intern(candidate.as_str());
        }
        index += 1;
    }
}

/// Preserves ES3 completion-value semantics for top-level legacy scripts by
/// assigning every top-level / control-flow expression statement into `slot`
/// (`$last = (expr);`), while leaving `finally`, variable declarations, loop
/// headers, and nested function bodies untouched.
struct LegacyCompletion<'i> {
    interner: &'i mut Interner,
    slot: Sym,
}

impl LegacyCompletion<'_> {
    fn assign_last(&self, rhs: Expression) -> Expression {
        let target = AssignTarget::Identifier(Identifier::new(self.slot, span()));
        Assign::new(AssignOp::Assign, target, rhs).into()
    }
}

impl<'ast> VisitorMut<'ast> for LegacyCompletion<'_> {
    type BreakTy = ();

    fn visit_statement_mut(&mut self, node: &'ast mut Statement) -> ControlFlow<()> {
        match node {
            Statement::Expression(expr) => {
                let inner = std::mem::replace(
                    expr,
                    Expression::Identifier(Identifier::new(Sym::EMPTY_STRING, span())),
                );
                *expr = self.assign_last(Parenthesized::new(inner, span()).into());
                ControlFlow::Continue(())
            }
            Statement::Try(try_stmt) if try_stmt.catch().is_some() => {
                let saved = fresh_sym(self.interner, "$saved");
                let mut try_block = try_stmt.block().clone();
                self.visit_block_mut(&mut try_block)?;
                let catch = try_stmt.catch().expect("checked is_some");
                let mut catch_block = catch.block().clone();
                self.visit_block_mut(&mut catch_block)?;

                let slot_ident = Identifier::new(self.slot, span());
                let saved_ident = Identifier::new(saved, span());
                let restore: StatementListItem =
                    Statement::Expression(self.assign_last(Expression::Identifier(saved_ident)))
                        .into();
                let mut catch_stmts =
                    Vec::with_capacity(1 + catch_block.statement_list().statements().len());
                catch_stmts.push(restore);
                catch_stmts.extend(catch_block.statement_list().statements().iter().cloned());
                let new_catch = Catch::new(
                    catch.parameter().cloned(),
                    Block::from((catch_stmts, LinearPosition::default())),
                );
                let handler = match try_stmt.finally().cloned() {
                    Some(finally) => ErrorHandler::Full(new_catch, finally),
                    None => ErrorHandler::Catch(new_catch),
                };
                let new_try = Try::new(try_block, handler);
                let save_vars = VariableList::new(Box::new([Variable::from_identifier(
                    saved_ident,
                    Some(Expression::Identifier(slot_ident)),
                )]))
                .expect("non-empty variable list");
                let save_stmt: StatementListItem = Statement::Var(VarDeclaration(save_vars)).into();
                *node = Statement::Block(Block::from((
                    vec![save_stmt, Statement::Try(new_try).into()],
                    LinearPosition::default(),
                )));
                ControlFlow::Continue(())
            }
            Statement::Block(_)
            | Statement::If(_)
            | Statement::DoWhileLoop(_)
            | Statement::WhileLoop(_)
            | Statement::ForLoop(_)
            | Statement::ForInLoop(_)
            | Statement::ForOfLoop(_)
            | Statement::Switch(_)
            | Statement::Try(_)
            | Statement::Labelled(_)
            | Statement::With(_) => node.visit_with_mut(self),
            Statement::Var(_)
            | Statement::Empty
            | Statement::Continue(_)
            | Statement::Break(_)
            | Statement::Return(_)
            | Statement::Throw(_)
            | Statement::Debugger => ControlFlow::Continue(()),
        }
    }

    fn visit_expression_mut(&mut self, _: &'ast mut Expression) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    fn visit_declaration_mut(&mut self, _: &'ast mut Declaration) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    fn visit_function_declaration_mut(
        &mut self,
        _: &'ast mut FunctionDeclaration,
    ) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    fn visit_for_loop_initializer_mut(
        &mut self,
        _: &'ast mut ForLoopInitializer,
    ) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    fn visit_iterable_loop_initializer_mut(
        &mut self,
        _: &'ast mut IterableLoopInitializer,
    ) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }

    fn visit_finally_mut(&mut self, _: &'ast mut Finally) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }
}

/// The helper for an arithmetic operator; none for `**`, which takes numbers only.
fn helper(op: ArithmeticOp) -> Option<&'static str> {
    match op {
        ArithmeticOp::Add => Some("$add"),
        ArithmeticOp::Sub => Some("$sub"),
        ArithmeticOp::Mul => Some("$mul"),
        ArithmeticOp::Div => Some("$div"),
        ArithmeticOp::Mod => Some("$mod"),
        ArithmeticOp::Exp => None,
    }
}

/// The helper for a compound assignment such as `+=`.
fn assign_helper(op: AssignOp) -> Option<&'static str> {
    match op {
        AssignOp::Add => Some("$add"),
        AssignOp::Sub => Some("$sub"),
        AssignOp::Mul => Some("$mul"),
        AssignOp::Div => Some("$div"),
        AssignOp::Mod => Some("$mod"),
        _ => None,
    }
}

impl<'ast> VisitorMut<'ast> for Rewrite<'_> {
    type BreakTy = ();

    /// A string is printed between double quotes as it is held, so its
    /// value is held escaped for that form: read back, the source gives the
    /// value it was written with.
    fn visit_literal_mut(&mut self, node: &'ast mut Literal) -> ControlFlow<()> {
        if let LiteralKind::String(sym) = node.kind_mut() {
            *sym = self.escaped(*sym, Quote::Double);
        }
        ControlFlow::Continue(())
    }

    /// A template's text is printed between backquotes as it is held, so it
    /// is held escaped for that form.
    fn visit_template_element_mut(&mut self, node: &'ast mut TemplateElement) -> ControlFlow<()> {
        match node {
            TemplateElement::String(sym) => {
                *sym = self.escaped(*sym, Quote::Back);
                ControlFlow::Continue(())
            }
            TemplateElement::Expr(expression) => self.visit_expression_mut(expression),
        }
    }

    fn visit_expression_mut(&mut self, node: &'ast mut Expression) -> ControlFlow<()> {
        node.visit_with_mut(self)?;
        let placeholder =
            || Expression::Identifier(Identifier::new(boa_interner::Sym::EMPTY_STRING, span()));
        let replaced = match node {
            Expression::Binary(binary) => match binary.op() {
                BinaryOp::Arithmetic(op) => helper(op).map(|name| {
                    let lhs = std::mem::replace(binary.lhs_mut(), placeholder());
                    let rhs = std::mem::replace(binary.rhs_mut(), placeholder());
                    self.call(name, vec![lhs, rhs])
                }),
                _ => None,
            },
            Expression::Unary(unary) if unary.op() == UnaryOp::Minus => {
                let target = std::mem::replace(unary.target_mut(), placeholder());
                Some(self.call("$neg", vec![target]))
            }
            Expression::Assign(assign) => {
                let target: Option<Expression> = match assign.lhs() {
                    AssignTarget::Identifier(identifier) => Some((*identifier).into()),
                    AssignTarget::Access(access) => Some(access.clone().into()),
                    AssignTarget::Pattern(_) => None,
                };
                match (assign_helper(assign.op()), target) {
                    (Some(name), Some(target)) => {
                        let rhs = assign.rhs().clone();
                        let value = self.call(name, vec![target, rhs]);
                        Some(Assign::new(AssignOp::Assign, assign.lhs().clone(), value).into())
                    }
                    _ => None,
                }
            }
            Expression::Call(call)
                if self.dialect == Dialect::Legacy
                    && matches!(call.function(), Expression::This(_)) =>
            {
                let args = call.args().to_vec();
                Some(self.call("thisLayer", args))
            }
            _ => None,
        };
        if let Some(replaced) = replaced {
            *node = replaced;
        }
        ControlFlow::Continue(())
    }
}

#[cfg(test)]
#[path = "../tests/unit/rewrite.rs"]
mod tests;
