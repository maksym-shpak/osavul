//! Записи функцій TypeScript і TSX: імена, написані межі та параметри на одному дереві Oxc.
//!
//! Модуль визначає, які функції мають окремий запис, а також рахує структурну глибину
//! (`nesting`); бали розподіляють чинні лічильники за вузлами записів (`Found::node`).
//! Для історії функцій той самий обхід збирає власників, вид і байтові межі оголошення
//! (`Raw`): публічні координати лишаються редакторськими й історичного ключа не задають.

use crate::function_metrics::{
    Described, Descriptor, Draft, Extent, Fragment, FunctionRecord, Ledger, LineMap, Nodes, Scope,
    ScopeKind, Totals,
};
use crate::ts_source::{ScoreError, with_parsed};
use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Token;
use oxc_span::{GetSpan, Span};
use oxc_syntax::scope::ScopeFlags;
use std::collections::HashMap;

/// Межі тіл функцій і стрілок у виразі: ім'я й сигнатура лишаються в ключі області.
#[derive(Default)]
struct FunctionSpans {
    spans: Vec<(u32, u32)>,
    /// Маскувати функцію повністю, разом з іменем і сигнатурою.
    whole: bool,
}

impl<'a> Visit<'a> for FunctionSpans {
    fn visit_function(&mut self, it: &Function<'a>, _flags: ScopeFlags) {
        if self.whole {
            self.spans.push((it.span.start, it.span.end));
        } else if let Some(body) = &it.body {
            self.spans.push((body.span.start, body.span.end));
        }
    }

    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
        let b = if self.whole { it.span } else { it.body.span() };
        self.spans.push((b.start, b.end));
    }
}

/// Розділяє грубий ключ області заголовка циклу (без імен і сигнатур колбеків) і точний
/// (з ними, без тіл). Зіставлення спершу використовує точний, а грубий лишає для чистого
/// перейменування колбека.
pub const HEAD_FINE: char = '\u{1}';

/// Знайдена функція: її вузол (межі `Function` чи стрілки) і дані запису без балів.
#[derive(Debug, PartialEq, Eq)]
pub struct Found {
    pub node: (u32, u32),
    pub draft: Draft,
    raw: Raw,
}

/// Опис запису до сортування: власники, вид і байтові межі в підготовленому тексті.
#[derive(Debug, PartialEq, Eq)]
struct Raw {
    scope: Vec<Scope>,
    owners: Vec<usize>,
    kind: &'static str,
    decl: (usize, usize),
    name: Option<(usize, usize)>,
    /// Внутрішнє ім'я для зіставлення: публічне або статично написаний ключ (рядок, число, `#x`).
    label: Option<String>,
    /// Спільний заголовок оператора з кількома деклараторами (`export const `).
    head: Option<(usize, usize)>,
    /// Кількість деклараторів оператора зі спільним заголовком.
    siblings: usize,
    /// Індекс найближчого охопного запису в порядку `Finder::out`.
    parent: Option<usize>,
    /// Власна область запису (елемент `scope` його вкладених записів).
    own: Option<Scope>,
}

/// Вид і межі оголошення запису.
struct Shape {
    kind: &'static str,
    decl: (u32, u32),
    head: Option<(u32, u32)>,
    siblings: usize,
}

/// Ім'я та зсув токена, з якого його взято.
type Name = Option<(String, u32)>;

/// Прив'язка, яку батьківський вузол задає функції-значенню або контейнеру-значенню.
struct Binding {
    name: Name,
    /// Початок оголошення для одиночного декларатора змінної.
    start: Option<u32>,
    kind: &'static str,
    /// Власне оголошення: від першого належного токена до кінця значення.
    decl: Option<(u32, u32)>,
    /// Внутрішнє ім'я, коли публічного немає.
    label: Name,
    /// Спільний заголовок оператора з кількома деклараторами.
    head: Option<(u32, u32)>,
    /// Кількість деклараторів оператора зі спільним заголовком.
    siblings: usize,
}

impl Binding {
    fn plain(name: Name, start: Option<u32>, decl: Option<(u32, u32)>) -> Self {
        Self {
            name,
            start,
            kind: "function",
            decl,
            label: None,
            head: None,
            siblings: 0,
        }
    }
}

/// Знаходить функції з тілом у погоджених позиціях. Шлях лише обирає режим парсера.
#[cfg(test)]
pub fn find(path: &[u8], content: &[u8]) -> Result<Vec<Found>, ScoreError> {
    with_parsed(path, content, |text, program, tokens| {
        collect(text, program, tokens)
    })
}

fn collect(text: &str, program: &Program<'_>, tokens: &[Token]) -> Vec<Found> {
    let mut finder = Finder {
        text,
        map: LineMap::new(text),
        tokens,
        bindings: HashMap::new(),
        members: HashMap::new(),
        exports: HashMap::new(),
        roles: HashMap::new(),
        scopes: Vec::new(),
        owners: Vec::new(),
        next_owner: 0,
        current: None,
        out: Vec::new(),
    };
    finder.visit_program(program);
    finder.out
}

/// Записи функцій файла з балами власників і значення `outside`. Один розбір обслуговує
/// пошук записів, структурну глибину й обидва лічильники.
pub fn analyze(path: &[u8], content: &[u8]) -> Result<(Vec<FunctionRecord>, Totals), ScoreError> {
    with_parsed(path, content, |text, program, tokens| {
        fill(text, program, collect(text, program, tokens), true, false).finish()
    })
}

/// Записи з метриками й внутрішніми описами власного тексту, у порядку `analyze`.
pub fn analyze_described(
    path: &[u8],
    content: &[u8],
) -> Result<(Vec<Described>, Totals), ScoreError> {
    with_parsed(path, content, |text, program, tokens| {
        fill(text, program, collect(text, program, tokens), true, true).finish_described()
    })
}

/// Лише описи у порядку `analyze`: історичним версіям складність не потрібна.
pub fn describe(path: &[u8], content: &[u8]) -> Result<Vec<Descriptor>, ScoreError> {
    with_parsed(path, content, |text, program, tokens| {
        fill(text, program, collect(text, program, tokens), false, true)
            .finish_described()
            .0
            .into_iter()
            .map(|d| d.descriptor)
            .collect()
    })
}

/// Зливає сусідні текстові фрагменти: межа між частинами не є частиною написаного тексту.
fn coalesce(parts: Vec<Fragment>) -> Vec<Fragment> {
    let mut out: Vec<Fragment> = Vec::with_capacity(parts.len());
    for part in parts {
        match (out.last_mut(), part) {
            (Some(Fragment::Text(prev)), Fragment::Text(next)) => prev.push_str(&next),
            (_, part) => out.push(part),
        }
    }
    out
}

/// Запис, що лежить у межах оголошення іншого запису (функція в декораторі чи ключі), обходиться
/// до того, як власник стає охопним. Текстово він належить власнику, тож його область і охопний
/// запис виправляються за вкладенням меж; вкладені в нього записи переносяться разом.
fn adopt_enclosed(found: &mut [Found]) {
    let chain_has = |found: &[Found], mut at: Option<usize>, target: usize| {
        while let Some(i) = at {
            if i == target {
                return true;
            }
            at = found[i].raw.parent;
        }
        false
    };
    for f in 0..found.len() {
        let (a, b) = found[f].raw.decl;
        let owner = (0..found.len())
            .filter(|&g| g != f && !chain_has(found, found[f].raw.parent, g))
            .filter(|&g| {
                let (x, y) = found[g].raw.decl;
                x <= a && b <= y && (x, y) != (a, b)
            })
            .min_by_key(|&g| found[g].raw.decl.1 - found[g].raw.decl.0);
        let Some(g) = owner else { continue };
        let Some(own) = found[g].raw.own.clone() else {
            continue;
        };
        let old_len = found[f].raw.scope.len();
        let base = found[g].raw.scope.len();
        let mut scope = found[g].raw.scope.clone();
        scope.push(own);
        let mut owners = found[g].raw.owners.clone();
        // Екземпляр власного контейнера невідомий; хвіст області порожній, тож він не читається.
        owners.push(usize::MAX);
        let mut f_scope = scope.clone();
        let mut f_owners = owners.clone();
        f_scope.extend(found[f].raw.scope.iter().skip(base).cloned());
        f_owners.extend(found[f].raw.owners.iter().skip(base).copied());
        let moved: Vec<usize> = (0..found.len())
            .filter(|&i| i != f && chain_has(found, found[i].raw.parent, f))
            .collect();
        for i in moved {
            let raw = &mut found[i].raw;
            let shift = |len: usize| len.min(old_len);
            let tail_scope = raw.scope.split_off(shift(raw.scope.len()));
            let tail_owners = raw.owners.split_off(shift(raw.owners.len()));
            raw.scope = f_scope.clone();
            raw.owners = f_owners.clone();
            raw.scope.extend(tail_scope);
            raw.owners.extend(tail_owners);
        }
        let raw = &mut found[f].raw;
        raw.scope = f_scope;
        raw.owners = f_owners;
        raw.parent = Some(g);
    }
}

/// Облік записів: за `describe` кожен запис дістає опис, за `metrics` — глибину й бали.
fn fill(
    text: &str,
    program: &Program<'_>,
    mut found: Vec<Found>,
    metrics: bool,
    describe: bool,
) -> Ledger {
    let nodes: Nodes = found.iter().enumerate().map(|(i, f)| (f.node, i)).collect();
    if metrics {
        let mut depth = Depth {
            nodes: &nodes,
            max: vec![0; found.len()],
            current: None,
            level: 0,
        };
        depth.visit_program(program);
        for (f, max) in found.iter_mut().zip(depth.max) {
            f.draft.nesting = max;
        }
    }
    let mut nested: Vec<Vec<(usize, usize)>> = vec![Vec::new(); found.len()];
    if describe {
        adopt_enclosed(&mut found);
        // Спільний заголовок (`const `) належить записам, лише коли записано всі декларатори:
        // тоді маркер першого охоплює його, і зовнішня функція заголовка не містить.
        let mut shared: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (i, f) in found.iter().enumerate() {
            if let Some(head) = f.raw.head.filter(|&(a, b)| a < b) {
                shared.entry(head).or_default().push(i);
            }
        }
        let mut markers: Vec<(usize, usize)> = found.iter().map(|f| f.raw.decl).collect();
        for (head, members) in shared {
            if members.len() > 1
                && members
                    .iter()
                    .all(|&i| found[i].raw.siblings == members.len())
                && let Some(&first) = members.iter().min_by_key(|&&i| found[i].raw.decl.0)
            {
                markers[first].0 = head.0;
            }
        }
        for (i, f) in found.iter().enumerate() {
            if let Some(parent) = f.raw.parent {
                nested[parent].push(markers[i]);
            }
        }
    }
    let mut ledger = Ledger::default();
    for (f, nested) in found.into_iter().zip(nested) {
        if describe {
            let (plain, masked) = Extent {
                source: text,
                decl: f.raw.decl,
                name: f.raw.name,
                nested,
            }
            .fragments();
            let (mut plain, mut masked) = (plain, masked);
            if let Some((a, b)) = f.raw.head.filter(|&(a, b)| a < b) {
                let head = Fragment::Text(text[a..b].to_string());
                plain.insert(0, head.clone());
                masked.insert(0, head);
            }
            // Спільний заголовок і власний декларатор дають той самий текст, що й одиночний оператор.
            let (plain, masked) = (coalesce(plain), coalesce(masked));
            let descriptor = Descriptor {
                scope: f.raw.scope,
                owners: f.raw.owners,
                kind: f.raw.kind,
                name: f.raw.label,
                parent: f.raw.parent,
                text: plain,
                masked,
            };
            ledger.register_described(f.draft, descriptor);
        } else {
            ledger.register(f.draft);
        }
    }
    if metrics {
        crate::ts_cyclomatic::distribute(program, &nodes, &mut ledger);
        crate::ts_cognitive::distribute(program, &nodes, &mut ledger);
    }
    ledger
}

/// Структурна глибина записів: рівень лічиться окремо від когнітивного й у кожному записі
/// починається з нуля; функція без запису (колбек) його не скидає.
struct Depth<'n> {
    nodes: &'n Nodes,
    max: Vec<u32>,
    current: Option<usize>,
    level: u32,
}

impl Depth<'_> {
    fn enter_record<F: FnOnce(&mut Self)>(&mut self, key: (u32, u32), f: F) {
        let Some(&index) = self.nodes.get(&key) else {
            f(self);
            return;
        };
        let saved = (self.current, self.level);
        self.current = Some(index);
        self.level = 0;
        f(self);
        (self.current, self.level) = saved;
    }

    fn nest<F: FnOnce(&mut Self)>(&mut self, f: F) {
        self.level += 1;
        if let Some(i) = self.current {
            self.max[i] = self.max[i].max(self.level);
        }
        f(self);
        self.level -= 1;
    }

    /// Умова, заголовок і тіло конструкції виконуються на її рівні: вкладена конструкція в умові теж глибша.
    fn body<F: FnOnce(&mut Self)>(&mut self, f: F) {
        self.nest(f);
    }

    /// `else if` лишається на рівні свого `if`: він не вкладається в нього.
    fn chain<'a>(&mut self, it: &IfStatement<'a>) {
        if let Some(i) = self.current {
            self.max[i] = self.max[i].max(self.level + 1);
        }
        self.level += 1;
        self.visit_expression(&it.test);
        self.visit_statement(&it.consequent);
        match &it.alternate {
            Some(Statement::IfStatement(next)) => {
                self.level -= 1;
                self.chain(next);
                self.level += 1;
            }
            Some(other) => self.visit_statement(other),
            None => {}
        }
        self.level -= 1;
    }
}

impl<'a> Visit<'a> for Depth<'_> {
    fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
        self.enter_record((it.span.start, it.span.end), |d| {
            walk::walk_function(d, it, flags)
        });
    }

    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
        self.enter_record((it.span.start, it.span.end), |d| {
            walk::walk_arrow_function_expression(d, it)
        });
    }

    fn visit_if_statement(&mut self, it: &IfStatement<'a>) {
        self.chain(it);
    }

    fn visit_conditional_expression(&mut self, it: &ConditionalExpression<'a>) {
        self.nest(|d| {
            d.visit_expression(&it.test);
            d.visit_expression(&it.consequent);
            d.visit_expression(&it.alternate);
        });
    }

    fn visit_for_statement(&mut self, it: &ForStatement<'a>) {
        self.body(|d| {
            if let Some(init) = &it.init {
                d.visit_for_statement_init(init);
            }
            if let Some(test) = &it.test {
                d.visit_expression(test);
            }
            if let Some(update) = &it.update {
                d.visit_expression(update);
            }
            d.visit_statement(&it.body);
        });
    }

    fn visit_for_in_statement(&mut self, it: &ForInStatement<'a>) {
        self.body(|d| {
            d.visit_for_statement_left(&it.left);
            d.visit_expression(&it.right);
            d.visit_statement(&it.body);
        });
    }

    fn visit_for_of_statement(&mut self, it: &ForOfStatement<'a>) {
        self.body(|d| {
            d.visit_for_statement_left(&it.left);
            d.visit_expression(&it.right);
            d.visit_statement(&it.body);
        });
    }

    fn visit_while_statement(&mut self, it: &WhileStatement<'a>) {
        self.body(|d| {
            d.visit_expression(&it.test);
            d.visit_statement(&it.body);
        });
    }

    fn visit_do_while_statement(&mut self, it: &DoWhileStatement<'a>) {
        self.body(|d| {
            d.visit_statement(&it.body);
            d.visit_expression(&it.test);
        });
    }

    fn visit_catch_clause(&mut self, it: &CatchClause<'a>) {
        self.body(|d| {
            if let Some(param) = &it.param {
                d.visit_catch_parameter(param);
            }
            d.visit_block_statement(&it.body);
        });
    }

    fn visit_switch_statement(&mut self, it: &SwitchStatement<'a>) {
        self.body(|d| {
            d.visit_expression(&it.discriminant);
            for case in &it.cases {
                d.visit_switch_case(case);
            }
        });
    }
}

struct Finder<'t> {
    text: &'t str,
    map: LineMap<'t>,
    tokens: &'t [Token],
    bindings: HashMap<(u32, u32), Binding>,
    /// Методи, конструктори й аксесори: `Function` не має власного імені й початку.
    members: HashMap<(u32, u32), Binding>,
    /// Початок оператора `export` для внутрішньої декларації за її початком.
    exports: HashMap<u32, u32>,
    /// Синтаксична роль вузла без імені: ключ області, коли прив'язки немає.
    roles: HashMap<(u32, u32), &'static str>,
    scopes: Vec<Scope>,
    /// Ідентифікатори екземплярів власників, паралельно до `scopes`.
    owners: Vec<usize>,
    /// Лічильник екземплярів власників у порядку обходу: не залежить від зсувів у тексті.
    next_owner: usize,
    current: Option<usize>,
    out: Vec<Found>,
}

fn unwrap<'x, 'a>(mut e: &'x Expression<'a>) -> &'x Expression<'a> {
    loop {
        e = match e {
            Expression::ParenthesizedExpression(x) => &x.expression,
            Expression::TSAsExpression(x) => &x.expression,
            Expression::TSSatisfiesExpression(x) => &x.expression,
            Expression::TSNonNullExpression(x) => &x.expression,
            Expression::TSTypeAssertion(x) => &x.expression,
            _ => return e,
        };
    }
}

fn function_key(e: &Expression<'_>) -> Option<(u32, u32)> {
    match unwrap(e) {
        Expression::FunctionExpression(f) if f.body.is_some() => Some((f.span.start, f.span.end)),
        Expression::ArrowFunctionExpression(a) => Some((a.span.start, a.span.end)),
        _ => None,
    }
}

/// Вузол, що відкриває область або запис: функція, об'єкт чи клас-значення.
fn scope_key(e: &Expression<'_>) -> Option<(u32, u32)> {
    match unwrap(e) {
        Expression::ObjectExpression(o) => Some((o.span.start, o.span.end)),
        Expression::ClassExpression(c) => Some((c.span.start, c.span.end)),
        other => function_key(other),
    }
}

fn ident_name(id: &BindingIdentifier<'_>) -> Name {
    Some((id.name.to_string(), id.span.start))
}

fn pattern_name(p: &BindingPattern<'_>) -> Name {
    match p {
        BindingPattern::BindingIdentifier(id) => ident_name(id),
        _ => None,
    }
}

fn key_name(k: &PropertyKey<'_>) -> Name {
    match k {
        PropertyKey::StaticIdentifier(id) => Some((id.name.to_string(), id.span.start)),
        _ => None,
    }
}

fn target_ident<'x, 'a>(t: &'x AssignmentTarget<'a>) -> Option<&'x IdentifierReference<'a>> {
    let expr = match t {
        AssignmentTarget::AssignmentTargetIdentifier(id) => return Some(id),
        AssignmentTarget::TSAsExpression(x) => &x.expression,
        AssignmentTarget::TSSatisfiesExpression(x) => &x.expression,
        AssignmentTarget::TSNonNullExpression(x) => &x.expression,
        AssignmentTarget::TSTypeAssertion(x) => &x.expression,
        _ => return None,
    };
    match unwrap(expr) {
        Expression::Identifier(id) => Some(id),
        _ => None,
    }
}

fn ref_name(id: &IdentifierReference<'_>) -> Name {
    Some((id.name.to_string(), id.span.start))
}

/// Статичні члени належать класу, а не екземплярам, тож мають власний вид у ключі області.
fn method_kind(kind: MethodDefinitionKind, is_static: bool) -> &'static str {
    match (kind, is_static) {
        (MethodDefinitionKind::Constructor, _) => "constructor",
        (MethodDefinitionKind::Get, false) => "get",
        (MethodDefinitionKind::Get, true) => "static-get",
        (MethodDefinitionKind::Set, false) => "set",
        (MethodDefinitionKind::Set, true) => "static-set",
        (_, false) => "method",
        (_, true) => "static-method",
    }
}

impl Finder<'_> {
    /// Прив'язує значення до імені. `from` — перший належний токен оголошення; оголошення
    /// закінчується там, де закінчується записане значення (разом з обгортками типів).
    fn bind(&mut self, value: &Expression<'_>, name: Name, start: Option<u32>, from: u32) {
        let Some(key) = scope_key(value) else {
            return;
        };
        if name.is_none() {
            self.roles.entry(key).or_insert("unnamed-binding");
        }
        let decl = Some((from, value.span().end));
        let mut binding = Binding::plain(name, start, decl);
        // Функція-значення відрізняється від оголошення функції навіть за збігу імені.
        binding.kind = "value";
        self.bindings.insert(key, binding);
    }

    /// Запам'ятовує роль безіменного вузла в його власнику.
    fn role(&mut self, value: &Expression<'_>, role: &'static str) {
        if let Some(key) = scope_key(value) {
            self.roles.entry(key).or_insert(role);
        }
    }

    /// Внутрішнє ім'я статично написаного ключа без публічного імені.
    fn key_label(&self, k: &PropertyKey<'_>) -> Name {
        // Рядковий ключ ідентифікується значенням, а не написанням: лапки не змінюють власника.
        let span = match k {
            PropertyKey::StaticStringLiteral(s) => {
                if let Some(v) = s.value.as_str() {
                    return Some((v.to_string(), s.span.start));
                }
                s.span
            }
            PropertyKey::PrivateIdentifier(p) => p.span,
            other => match other.as_expression()? {
                Expression::StringLiteral(s) => {
                    if let Some(v) = s.value.as_str() {
                        return Some((v.to_string(), s.span.start));
                    }
                    s.span
                }
                Expression::NumericLiteral(n) => n.span,
                _ => return None,
            },
        };
        let written = self.text.get(span.start as usize..span.end as usize)?;
        Some((written.to_string(), span.start))
    }

    fn label(&mut self, value: &Expression<'_>, key: &PropertyKey<'_>) {
        if key_name(key).is_some() {
            return;
        }
        let label = self.key_label(key);
        if let Some(k) = scope_key(value)
            && let Some(b) = self.bindings.get_mut(&k)
        {
            b.label = label;
        }
    }

    /// Внутрішнє ім'я призначення статично написаному шляху (`a.b.run = …`); публічного імені немає.
    fn label_path(&mut self, value: &Expression<'_>, target: &AssignmentTarget<'_>) {
        fn is_path(e: &Expression<'_>) -> bool {
            match e {
                Expression::Identifier(_) | Expression::ThisExpression(_) => true,
                Expression::StaticMemberExpression(m) => !m.optional && is_path(&m.object),
                _ => false,
            }
        }
        let AssignmentTarget::StaticMemberExpression(m) = target else {
            return;
        };
        if m.optional || !is_path(&m.object) {
            return;
        }
        let span = m.span;
        // Ключ канонічний за токенами: коментарі й пробіли всередині шляху його не змінюють.
        let first = self.tokens.partition_point(|t| t.start() < span.start);
        let label: String = self.tokens[first..]
            .iter()
            .take_while(|t| t.end() <= span.end)
            .filter_map(|t| self.text.get(t.start() as usize..t.end() as usize))
            .collect();
        if let Some(k) = scope_key(value)
            && let Some(b) = self.bindings.get_mut(&k)
        {
            // Позиція — токен імені властивості: маскується лише він, написані пробіли шляху лишаються.
            b.label = Some((label, m.property.span.start));
        }
    }

    fn token_at_or_after(&self, from: u32) -> u32 {
        let i = self.tokens.partition_point(|t| t.start() < from);
        self.tokens.get(i).map_or(from, |t| t.start())
    }

    /// Початок сигнатури члена: після декораторів, разом із модифікаторами.
    fn member_start(&self, span: Span, decorators: &[Decorator<'_>]) -> u32 {
        match decorators.last() {
            Some(d) => self.token_at_or_after(d.span.end),
            None => span.start,
        }
    }

    /// Межі імені в підготовленому тексті; ім'я з екранованими символами не маскується.
    fn name_span(&self, name: &Name) -> Option<(usize, usize)> {
        let (n, at) = name.as_ref()?;
        let (a, b) = (*at as usize, *at as usize + n.len());
        if self.text.get(a..b) == Some(n.as_str()) {
            return Some((a, b));
        }
        // Канонічний шлях `a.b` може бути написаний із пробілами: ім'я — токен у `at`.
        let i = self.tokens.partition_point(|t| t.start() < *at);
        let t = self.tokens.get(i).filter(|t| t.start() == *at)?;
        let written = self.text.get(t.start() as usize..t.end() as usize)?;
        // Рядковий ключ: ім'я — значення, а токен включає лапки.
        let quoted = matches!(written.as_bytes().first(), Some(b'\'' | b'"'));
        (quoted || n.ends_with(written)).then_some((t.start() as usize, t.end() as usize))
    }

    /// Область, яку відкриває запис: іменована або безіменна за роллю.
    fn record_scope(&mut self, key: (u32, u32), name: &Name) -> Scope {
        match name {
            Some((n, _)) => Scope {
                kind: ScopeKind::Function,
                name: n.clone(),
            },
            None => self.anonymous(key, ""),
        }
    }

    fn anonymous(&mut self, key: (u32, u32), header: &str) -> Scope {
        self.anonymous_of(ScopeKind::Anonymous, key, header)
    }

    fn anonymous_of(&mut self, kind: ScopeKind, key: (u32, u32), header: &str) -> Scope {
        let role = self.roles.remove(&key).unwrap_or("expression");
        Scope {
            kind,
            name: format!("{role}|{header}"),
        }
    }

    /// Токени лексера між `from` і `to`, розділені одним пробілом: пробіли біля роздільників
    /// не змінюють ключ.
    fn tokens_between(&self, from: u32, to: u32) -> String {
        let first = self.tokens.partition_point(|t| t.start() < from);
        self.tokens[first..]
            .iter()
            .take_while(|t| t.end() <= to)
            .filter_map(|t| self.text.get(t.start() as usize..t.end() as usize))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Токени діапазону без тексту функцій, записаних у виразі заголовка: правка тіла
    /// колбека не повинна змінювати ключ області, у якій цей запис лежить.
    fn header_without_functions(&self, from: u32, to: u32, expr: &Expression<'_>) -> String {
        self.masked_header(from, to, expr, false)
    }

    fn masked_header(&self, from: u32, to: u32, expr: &Expression<'_>, whole: bool) -> String {
        let mut spans = FunctionSpans {
            spans: Vec::new(),
            whole,
        };
        spans.visit_expression(expr);
        let first = self.tokens.partition_point(|t| t.start() < from);
        self.tokens[first..]
            .iter()
            .take_while(|t| t.end() <= to)
            .filter(|t| {
                !spans
                    .spans
                    .iter()
                    .any(|(a, b)| t.start() >= *a && t.end() <= *b)
            })
            .filter_map(|t| self.text.get(t.start() as usize..t.end() as usize))
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        node: Span,
        name: Name,
        start: u32,
        params: &FormalParameters<'_>,
        body: Span,
        shape: Shape,
        label: Name,
    ) -> usize {
        let start_pos = self.map.pos(start as usize);
        let name_at = name
            .as_ref()
            .map_or(start_pos, |(_, at)| self.map.pos(*at as usize));
        // Прив'язка функції-значення з власним ім'ям ключує запис замість внутрішнього імені.
        let tag = label.or_else(|| name.clone());
        let count = params.items.len() + usize::from(params.rest.is_some());
        let raw = Raw {
            scope: self.scopes.clone(),
            owners: self.owners.clone(),
            kind: shape.kind,
            decl: (shape.decl.0 as usize, shape.decl.1 as usize),
            name: self.name_span(&tag),
            label: tag.map(|(n, _)| n),
            head: shape.head.map(|(a, b)| (a as usize, b as usize)),
            siblings: shape.siblings,
            parent: self.current,
            own: None,
        };
        let draft = Draft {
            name: name.map(|(n, _)| n),
            name_at,
            start: start_pos,
            body: self.map.body(body.start as usize, body.end as usize),
            nesting: 0,
            lines: self.map.lines(body.start as usize, body.end as usize),
            params: count as u32,
            test: false,
        };
        self.out.push(Found {
            node: (node.start, node.end),
            draft,
            raw,
        });
        self.out.len() - 1
    }

    /// Обходить вміст запису в його власній області й із власним охопним записом.
    fn within<R>(&mut self, scope: Scope, index: usize, walk: impl FnOnce(&mut Self) -> R) -> R {
        let saved = self.current.replace(index);
        self.scopes.push(scope);
        self.owners.push(self.next_owner);
        self.next_owner += 1;
        let result = walk(self);
        self.owners.pop();
        self.scopes.pop();
        self.current = saved;
        result
    }

    /// Обходить вміст контейнера, що не є записом.
    fn contained(&mut self, scope: Scope, walk: impl FnOnce(&mut Self)) {
        self.scopes.push(scope);
        self.owners.push(self.next_owner);
        self.next_owner += 1;
        walk(self);
        self.owners.pop();
        self.scopes.pop();
    }

    fn member(
        &mut self,
        value: &Function<'_>,
        name: Name,
        start: u32,
        kind: &'static str,
        decl: (u32, u32),
        label: Name,
    ) {
        if value.body.is_some() {
            self.members.insert(
                (value.span.start, value.span.end),
                Binding {
                    name,
                    start: Some(start),
                    kind,
                    decl: Some(decl),
                    label,
                    head: None,
                    siblings: 0,
                },
            );
        }
    }
}

impl<'a> Visit<'a> for Finder<'_> {
    fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
        let key = (it.span.start, it.span.end);
        let mut recorded = None;
        if let Some(body) = &it.body {
            let own = it.id.as_ref().and_then(ident_name);
            let binding = self
                .members
                .remove(&key)
                .or_else(|| self.bindings.remove(&key));
            if own.is_some() || binding.is_some() {
                let b = binding.unwrap_or_else(|| {
                    let mut plain = Binding::plain(None, None, None);
                    // Іменований функційний вираз без прив'язки не є оголошенням: інакше
                    // він ділить ключ області з однойменним оголошенням.
                    if it.r#type == FunctionType::FunctionExpression {
                        plain.kind = "function-expression";
                    }
                    plain
                });
                let label = match (&own, &b.name) {
                    (Some(_), Some(_)) => b.name.clone(),
                    _ => b.label.clone(),
                };
                let name = own.or(b.name);
                let from = self.exports.get(&it.span.start).copied();
                let decl = b
                    .decl
                    .unwrap_or((from.unwrap_or(it.span.start), it.span.end));
                let index = self.push(
                    it.span,
                    name.clone(),
                    b.start.unwrap_or(it.span.start),
                    &it.params,
                    body.span,
                    Shape {
                        kind: b.kind,
                        decl,
                        head: b.head,
                        siblings: b.siblings,
                    },
                    label.clone(),
                );
                let tag = label.or(name);
                let scope = self.record_scope(key, &tag);
                self.out[index].raw.own = Some(scope.clone());
                recorded = Some((index, scope));
            }
        }
        match recorded {
            Some((index, scope)) => self.within(scope, index, |f| {
                walk::walk_function(f, it, flags);
            }),
            None => {
                let header = match &it.body {
                    Some(body) => self.tokens_between(it.span.start, body.span.start),
                    None => String::new(),
                };
                let scope = self.anonymous(key, &header);
                self.contained(scope, |f| walk::walk_function(f, it, flags));
            }
        }
    }

    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
        let key = (it.span.start, it.span.end);
        let Some(b) = self.bindings.remove(&key) else {
            // Колбек без запису лишається текстом власника, але його локальні функції
            // отримують область за роллю й заголовком.
            let header = self.tokens_between(it.span.start, it.body.span().start);
            let scope = self.anonymous(key, &header);
            return self.contained(scope, |f| walk::walk_arrow_function_expression(f, it));
        };
        let start = b.start.unwrap_or(it.span.start);
        let decl = b.decl.unwrap_or(key);
        let index = self.push(
            it.span,
            b.name.clone(),
            start,
            &it.params,
            it.body.span(),
            Shape {
                kind: b.kind,
                decl,
                head: b.head,
                siblings: b.siblings,
            },
            b.label.clone(),
        );
        let tag = b.name.clone().or(b.label);
        let scope = self.record_scope(key, &tag);
        self.out[index].raw.own = Some(scope.clone());
        self.within(scope, index, |f| {
            walk::walk_arrow_function_expression(f, it);
        });
    }

    fn visit_class(&mut self, it: &Class<'a>) {
        let key = (it.span.start, it.span.end);
        let bound = self.bindings.remove(&key).and_then(|b| b.name.or(b.label));
        // Прив'язка класу-значення ключує область замість його внутрішнього імені.
        let scope = match bound.or_else(|| it.id.as_ref().and_then(ident_name)) {
            Some((name, _)) => Scope {
                kind: ScopeKind::Class,
                name,
            },
            None => {
                // Заголовок — усе між ключовим словом `class` і тілом, включно з `implements`.
                let after = self
                    .token_at_or_after(it.decorators.last().map_or(it.span.start, |d| d.span.end));
                let from = self
                    .text
                    .get(after as usize..)
                    .filter(|rest| rest.starts_with("class"))
                    .map_or(after, |_| after + 5);
                let header = self.tokens_between(from, it.body.span.start);
                self.anonymous_of(ScopeKind::AnonymousClass, key, &header)
            }
        };
        self.contained(scope, |f| walk::walk_class(f, it));
    }

    /// Кожна гілка `if` відкриває власну область: роль і токени умови, як у Rust.
    fn visit_if_statement(&mut self, it: &IfStatement<'a>) {
        self.visit_expression(&it.test);
        let header = self.header_without_functions(
            it.test.span().start,
            it.consequent.span().start,
            &it.test,
        );
        let then = Scope {
            kind: ScopeKind::Branch,
            name: format!("then|{header}"),
        };
        self.contained(then, |f| f.visit_statement(&it.consequent));
        if let Some(alternate) = &it.alternate {
            let scope = Scope {
                kind: ScopeKind::Branch,
                name: format!("else|{header}"),
            };
            self.contained(scope, |f| f.visit_statement(alternate));
        }
    }

    /// Кожна гілка `switch` відкриває область за роллю й токенами мітки.
    fn visit_switch_case(&mut self, it: &SwitchCase<'a>) {
        let name = match &it.test {
            Some(test) => {
                self.visit_expression(test);
                let header =
                    self.header_without_functions(test.span().start, test.span().end, test);
                format!("case|{header}")
            }
            None => "default|".to_string(),
        };
        let scope = Scope {
            kind: ScopeKind::Branch,
            name,
        };
        self.contained(scope, |f| {
            for s in &it.consequent {
                f.visit_statement(s);
            }
        });
    }

    /// Кожен цикл `for…of`/`for…in` відкриває область за роллю й токенами заголовка:
    /// локальні записи з однаковим текстом у різних циклах не змішуються.
    fn visit_for_of_statement(&mut self, it: &ForOfStatement<'a>) {
        let header =
            self.header_without_functions(it.left.span().start, it.body.span().start, &it.right);
        let scope = Scope {
            kind: ScopeKind::Branch,
            name: format!("for-of|{header}"),
        };
        // Записи в заголовку не залежать від власних імені й сигнатури: чисте
        // перейменування колбека лишає його в тій самій області.
        let head = Scope {
            kind: ScopeKind::Branch,
            name: format!(
                "for-of-head|{}{HEAD_FINE}{}",
                self.masked_header(it.left.span().start, it.body.span().start, &it.right, true),
                self.header_without_functions(
                    it.left.span().start,
                    it.body.span().start,
                    &it.right
                )
            ),
        };
        self.contained(head, |f| {
            f.visit_for_statement_left(&it.left);
            f.visit_expression(&it.right);
        });
        self.contained(scope, |f| f.visit_statement(&it.body));
    }

    fn visit_for_in_statement(&mut self, it: &ForInStatement<'a>) {
        let header =
            self.header_without_functions(it.left.span().start, it.body.span().start, &it.right);
        let scope = Scope {
            kind: ScopeKind::Branch,
            name: format!("for-in|{header}"),
        };
        // Записи в заголовку не залежать від власних імені й сигнатури: чисте
        // перейменування колбека лишає його в тій самій області.
        let head = Scope {
            kind: ScopeKind::Branch,
            name: format!(
                "for-in-head|{}{HEAD_FINE}{}",
                self.masked_header(it.left.span().start, it.body.span().start, &it.right, true),
                self.header_without_functions(
                    it.left.span().start,
                    it.body.span().start,
                    &it.right
                )
            ),
        };
        self.contained(head, |f| {
            f.visit_for_statement_left(&it.left);
            f.visit_expression(&it.right);
        });
        self.contained(scope, |f| f.visit_statement(&it.body));
    }

    fn visit_object_expression(&mut self, it: &ObjectExpression<'a>) {
        let key = (it.span.start, it.span.end);
        let scope = match self.bindings.remove(&key).and_then(|b| b.name.or(b.label)) {
            Some((name, _)) => Scope {
                kind: ScopeKind::Object,
                name,
            },
            None => self.anonymous_of(ScopeKind::AnonymousObject, key, ""),
        };
        self.contained(scope, |f| walk::walk_object_expression(f, it));
    }

    fn visit_ts_namespace_declaration(&mut self, it: &TSNamespaceDeclaration<'a>) {
        let scope = Scope {
            kind: ScopeKind::Module,
            name: it.id.name.to_string(),
        };
        self.contained(scope, |f| walk::walk_ts_namespace_declaration(f, it));
    }

    fn visit_method_definition(&mut self, it: &MethodDefinition<'a>) {
        let name = if it.kind == MethodDefinitionKind::Constructor {
            Some(("constructor".to_string(), it.key.span().start))
        } else {
            key_name(&it.key)
        };
        let start = self.member_start(it.span, &it.decorators);
        let kind = method_kind(it.kind, it.r#static);
        let label = if name.is_none() {
            self.key_label(&it.key)
        } else {
            None
        };
        self.member(
            &it.value,
            name,
            start,
            kind,
            (it.span.start, it.span.end),
            label,
        );
        walk::walk_method_definition(self, it);
    }

    fn visit_property_definition(&mut self, it: &PropertyDefinition<'a>) {
        if let Some(v) = &it.value {
            self.bind(v, key_name(&it.key), None, it.span.start);
            self.label(v, &it.key);
        }
        walk::walk_property_definition(self, it);
    }

    fn visit_accessor_property(&mut self, it: &AccessorProperty<'a>) {
        if let Some(v) = &it.value {
            self.bind(v, key_name(&it.key), None, it.span.start);
            self.label(v, &it.key);
        }
        walk::walk_accessor_property(self, it);
    }

    fn visit_object_property(&mut self, it: &ObjectProperty<'a>) {
        if it.method || it.kind != PropertyKind::Init {
            if let Expression::FunctionExpression(f) = &it.value {
                let kind = match it.kind {
                    PropertyKind::Get => "get",
                    PropertyKind::Set => "set",
                    PropertyKind::Init => "method",
                };
                self.member(
                    f,
                    key_name(&it.key),
                    it.span.start,
                    kind,
                    (it.span.start, it.span.end),
                    self.key_label(&it.key),
                );
            }
        } else {
            self.bind(&it.value, key_name(&it.key), None, it.span.start);
            self.label(&it.value, &it.key);
        }
        walk::walk_object_property(self, it);
    }

    fn visit_variable_declaration(&mut self, it: &VariableDeclaration<'a>) {
        let single = it.declarations.len() == 1;
        let head = self
            .exports
            .get(&it.span.start)
            .copied()
            .unwrap_or(it.span.start);
        for d in &it.declarations {
            if let Some(init) = &d.init {
                // У спільній декларації текст функції не містить сусідніх змінних.
                let from = if single { head } else { d.span.start };
                self.bind(
                    init,
                    pattern_name(&d.id),
                    single.then_some(it.span.start),
                    from,
                );
                if !single
                    && let Some(k) = scope_key(init)
                    && let Some(b) = self.bindings.get_mut(&k)
                {
                    b.head = Some((head, it.declarations[0].span.start));
                    b.siblings = it.declarations.len();
                }
            }
        }
        walk::walk_variable_declaration(self, it);
    }

    fn visit_export_declaration(&mut self, it: &ExportDeclaration<'a>) {
        match &it.declaration {
            Declaration::FunctionDeclaration(f) => {
                self.exports.insert(f.span.start, it.span.start);
            }
            Declaration::VariableDeclaration(v) => {
                self.exports.insert(v.span.start, it.span.start);
            }
            _ => {}
        }
        walk::walk_export_declaration(self, it);
    }

    fn visit_assignment_pattern(&mut self, it: &AssignmentPattern<'a>) {
        self.bind(&it.right, pattern_name(&it.left), None, it.span.start);
        walk::walk_assignment_pattern(self, it);
    }

    fn visit_formal_parameter(&mut self, it: &FormalParameter<'a>) {
        if let Some(init) = &it.initializer {
            self.bind(init, pattern_name(&it.pattern), None, it.span.start);
        }
        walk::walk_formal_parameter(self, it);
    }

    fn visit_assignment_expression(&mut self, it: &AssignmentExpression<'a>) {
        let ident = target_ident(&it.left);
        let from = it.span.start;
        match it.operator {
            AssignmentOperator::Assign => {
                self.bind(&it.right, ident.and_then(ref_name), None, from);
                if ident.is_none() {
                    self.label_path(&it.right, &it.left);
                }
            }
            AssignmentOperator::LogicalOr
            | AssignmentOperator::LogicalAnd
            | AssignmentOperator::LogicalNullish => {
                if let Some(id) = ident {
                    self.bind(&it.right, ref_name(id), None, from);
                }
            }
            _ => {}
        }
        walk::walk_assignment_expression(self, it);
    }

    fn visit_assignment_target_with_default(&mut self, it: &AssignmentTargetWithDefault<'a>) {
        let name = target_ident(&it.binding).and_then(ref_name);
        self.bind(&it.init, name, None, it.span.start);
        walk::walk_assignment_target_with_default(self, it);
    }

    fn visit_assignment_target_property_identifier(
        &mut self,
        it: &AssignmentTargetPropertyIdentifier<'a>,
    ) {
        if let Some(init) = &it.init {
            self.bind(init, ref_name(&it.binding), None, it.span.start);
        }
        walk::walk_assignment_target_property_identifier(self, it);
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        for arg in &it.arguments {
            if let Some(e) = arg.as_expression() {
                self.role(e, "argument");
            }
        }
        walk::walk_call_expression(self, it);
    }

    fn visit_new_expression(&mut self, it: &NewExpression<'a>) {
        for arg in &it.arguments {
            if let Some(e) = arg.as_expression() {
                self.role(e, "argument");
            }
        }
        walk::walk_new_expression(self, it);
    }

    fn visit_return_statement(&mut self, it: &ReturnStatement<'a>) {
        if let Some(e) = &it.argument {
            self.role(e, "return");
        }
        walk::walk_return_statement(self, it);
    }

    fn visit_array_expression(&mut self, it: &ArrayExpression<'a>) {
        for el in &it.elements {
            if let Some(e) = el.as_expression() {
                self.role(e, "element");
            }
        }
        walk::walk_array_expression(self, it);
    }

    fn visit_export_default_declaration(&mut self, it: &ExportDefaultDeclaration<'a>) {
        match &it.declaration {
            ExportDefaultDeclarationKind::FunctionDeclaration(f) => {
                self.exports.insert(f.span.start, it.span.start);
                if f.id.is_none() && f.body.is_some() {
                    self.roles
                        .insert((f.span.start, f.span.end), "export-default");
                    self.bindings.insert(
                        (f.span.start, f.span.end),
                        Binding::plain(None, None, Some((it.span.start, f.span.end))),
                    );
                }
            }
            ExportDefaultDeclarationKind::ClassDeclaration(c) if c.id.is_none() => {
                // Клас-оголошення не є виразом, тож роль задається тут, як для виразу класу.
                self.roles
                    .insert((c.span.start, c.span.end), "export-default");
            }
            other => {
                if let Some(e) = other.as_expression() {
                    self.role(e, "export-default");
                    self.bind(e, None, None, it.span.start);
                }
            }
        }
        walk::walk_export_default_declaration(self, it);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(path: &str, src: &str) -> Vec<String> {
        let mut found = find(path.as_bytes(), src.as_bytes()).unwrap();
        found.sort_by_key(|f| (f.draft.name_at, f.draft.start, f.draft.body.from));
        found
            .iter()
            .map(|f| {
                let d = &f.draft;
                format!(
                    "{}@{}:{} s{}:{} b{}:{}-{}:{} p{} l{}",
                    d.name.as_deref().unwrap_or("-"),
                    d.name_at.line,
                    d.name_at.col,
                    d.start.line,
                    d.start.col,
                    d.body.from.line,
                    d.body.from.col,
                    d.body.to.line,
                    d.body.to.col,
                    d.params,
                    d.lines
                )
            })
            .collect()
    }

    fn brief(path: &str, src: &str) -> Vec<String> {
        let mut found = find(path.as_bytes(), src.as_bytes()).unwrap();
        found.sort_by_key(|f| (f.draft.name_at, f.draft.start, f.draft.body.from));
        found
            .iter()
            .map(|f| {
                let d = &f.draft;
                format!(
                    "{}@{}:{}/{}:{}",
                    d.name.as_deref().unwrap_or("-"),
                    d.name_at.line,
                    d.name_at.col,
                    d.start.line,
                    d.start.col
                )
            })
            .collect()
    }

    #[test]
    fn control_example_has_editor_positions() {
        let src = "export function pick(items: Item[], limit?: number) {\n  const out = [];\n  for (const item of items) {\n    if (item.ok && item.size > 0) {\n      out.push(item);\n    }\n  }\n  return out.filter((x) => x.size < (limit ?? 10));\n}\nfunction isBig(x: Item) { return x.size > 100 ? 1 : 0; }\nif (flag) start();\n";
        assert_eq!(
            show("a.ts", src),
            [
                "pick@1:17 s1:8 b1:53-9:2 p2 l9",
                "isBig@10:10 s10:1 b10:25-10:57 p1 l1"
            ]
        );
    }

    #[test]
    fn binding_contexts_and_names() {
        let cases: [(&str, &[&str]); 22] = [
            ("function f() {}", &["f@1:10/1:1"]),
            ("export async function f() {}", &["f@1:23/1:8"]),
            ("export default function () {}", &["-@1:16/1:16"]),
            ("export default function g() {}", &["g@1:25/1:16"]),
            ("export default () => {};", &["-@1:16/1:16"]),
            ("const f = () => {};", &["f@1:7/1:1"]),
            ("export const f = () => {};", &["f@1:14/1:8"]),
            (
                "const a = () => {}, b = function () {};",
                &["a@1:7/1:11", "b@1:21/1:25"],
            ),
            ("const f = function g() {};", &["g@1:20/1:1"]),
            (
                "foo(function cb() {}, () => {}, function () {});",
                &["cb@1:14/1:5"],
            ),
            (
                "const o = { f: () => {}, s: function () {} };",
                &["f@1:13/1:16", "s@1:26/1:29"],
            ),
            (
                "const o = { m() {}, async *am() {}, get x() { return 1; } };",
                &["m@1:13/1:13", "am@1:28/1:21", "x@1:41/1:37"],
            ),
            (
                "const o = { ['c']: () => {}, 'l': () => {}, 1: () => {} };",
                &["-@1:20/1:20", "-@1:35/1:35", "-@1:48/1:48"],
            ),
            (
                "x = () => {}; o.p = () => {}; x += () => {};",
                &["x@1:1/1:5", "-@1:21/1:21"],
            ),
            (
                "x ??= () => {}; x ||= () => {}; x &&= () => {}; o.q ||= () => {}; o.r &&= () => {}; o.s ??= () => {};",
                &["x@1:1/1:7", "x@1:17/1:23", "x@1:33/1:39"],
            ),
            (
                "function d(cb = () => {}, { p = () => {} } = {}, [q = () => {}] = []) {}",
                &["d@1:10/1:1", "cb@1:12/1:17", "p@1:29/1:33", "q@1:51/1:55"],
            ),
            (
                "const { z = () => {} } = o; const { k: y = () => {} } = o;",
                &["z@1:9/1:13", "y@1:40/1:44"],
            ),
            (
                "[x2 = () => {}] = arr; ({ pp = () => {} } = o);",
                &["x2@1:2/1:7", "pp@1:27/1:32"],
            ),
            (
                "class A { fld = () => 1; static sf = async (a) => a; #p = () => 1; ['k'] = () => 1; accessor ac = () => 1; }",
                &[
                    "fld@1:11/1:17",
                    "sf@1:33/1:38",
                    "-@1:59/1:59",
                    "-@1:76/1:76",
                    "ac@1:94/1:99",
                ],
            ),
            (
                "const c = cond ? () => {} : () => {}; const d = [() => {}]; const e = wrap(() => {});",
                &[],
            ),
            (
                "declare function f(): void; function g(): void; [1].map((x) => x); foo(function () {});",
                &[],
            ),
            (
                "function f() { const h = () => {}; }",
                &["f@1:10/1:1", "h@1:22/1:16"],
            ),
        ];
        for (src, want) in cases {
            assert_eq!(brief("a.ts", src), want, "{src}");
        }
    }

    #[test]
    fn transparent_wrappers_keep_binding() {
        for init in [
            "(() => {})",
            "((() => {}))",
            "(() => {}) as T",
            "(() => {}) satisfies T",
            "(() => {})!",
            "<T>(() => {})",
            "((() => {}) as T)!",
        ] {
            let src = format!("const f = {init};");
            assert_eq!(brief("a.ts", &src), ["f@1:7/1:1"], "{src}");
            let src = format!("x = {init}; y = 1;");
            let got = brief("a.ts", &src);
            assert!(
                got.len() == 1 && got[0].starts_with("x@1:1/"),
                "{src}: {got:?}"
            );
        }
        // Приведення `<T>` у TSX не розбирається парсером, решта обгорток діє.
        assert_eq!(brief("a.tsx", "const f = (() => {}) as T;"), ["f@1:7/1:1"]);
        assert!(find(b"a.tsx", b"const f = <T>(() => {});").is_err());
        // Інстанціювання типу не входить до прозорих обгорток.
        assert_eq!(brief("a.ts", "const f = g<number>;"), Vec::<String>::new());
    }

    #[test]
    fn members_start_after_decorators_with_modifiers() {
        let src = "abstract class C {\n  @dec() @dec2\n  public static async m(this: C, a, ...r) {}\n  constructor(private x: number) {}\n  get g() { return 1; }\n  set g(v) {}\n  abstract ab(): void;\n  ov(): void;\n  ov(a?: number) {}\n  #p() {}\n  ['k']() {}\n  'lit'() {}\n  @dec() decorated = function () {};\n}\n";
        assert_eq!(
            show("a.ts", src),
            [
                "m@3:23 s3:3 b3:43-3:45 p2 l1",
                "constructor@4:3 s4:3 b4:34-4:36 p1 l1",
                "g@5:7 s5:3 b5:11-5:24 p0 l1",
                "g@6:7 s6:3 b6:12-6:14 p1 l1",
                "ov@9:3 s9:3 b9:18-9:20 p1 l1",
                "-@10:3 s10:3 b10:8-10:10 p0 l1",
                "-@11:3 s11:3 b11:11-11:13 p0 l1",
                "-@12:3 s12:3 b12:11-12:13 p0 l1",
                "decorated@13:10 s13:22 b13:34-13:36 p0 l1",
            ]
        );
    }

    #[test]
    fn arrow_bodies_and_param_counting() {
        assert_eq!(
            show(
                "a.ts",
                "const f = (a, { b }, [c], d = 1, ...r) => (a);\nconst g = async function (this: T, x) {\n};"
            ),
            ["f@1:7 s1:1 b1:43-1:46 p5 l1", "g@2:7 s2:1 b2:39-3:2 p1 l2"]
        );
    }

    #[test]
    fn tsx_functions_and_generics() {
        assert_eq!(
            show(
                "a.tsx",
                "const C = () => <div />;\nconst G = <T,>(x: T) => x;"
            ),
            ["C@1:7 s1:1 b1:17-1:24 p0 l1", "G@2:7 s2:1 b2:25-2:26 p1 l1"]
        );
    }

    #[test]
    fn declaration_files_and_syntax_errors() {
        assert!(
            brief(
                "a.d.ts",
                "declare function f(): void; declare class C { m(): void; }"
            )
            .is_empty()
        );
        assert_eq!(
            find(b"a.ts", b"function (").unwrap_err(),
            ScoreError::Syntax
        );
        assert_eq!(find(b"a.ts", b"\xff").unwrap_err(), ScoreError::InvalidUtf8);
    }

    fn described(path: &str, src: &str) -> Vec<Described> {
        analyze_described(path.as_bytes(), src.as_bytes())
            .unwrap()
            .0
    }

    fn joined(d: &Descriptor) -> String {
        d.text
            .iter()
            .map(|f| match f {
                crate::function_metrics::Fragment::Text(t) => t.as_str(),
                crate::function_metrics::Fragment::Nested => "<nested>",
                crate::function_metrics::Fragment::Name => "<name>",
            })
            .collect()
    }

    fn scopes(d: &Descriptor) -> Vec<String> {
        d.scope
            .iter()
            .map(|s| format!("{:?}:{}", s.kind, s.name))
            .collect()
    }

    #[test]
    fn local_functions_in_unrecorded_callbacks_get_distinct_owners() {
        let src = "function outer() {\n  install((kind: number) => { function run() { return 1; } });\n  install((kind: string) => { function run() { return 1; } });\n}\n";
        let got = described("a.ts", src);
        let runs: Vec<_> = got
            .iter()
            .filter(|d| d.descriptor.name.as_deref() == Some("run"))
            .map(|d| scopes(&d.descriptor))
            .collect();
        assert_eq!(runs.len(), 2);
        assert_ne!(runs[0], runs[1]);
    }

    #[test]
    fn descriptors_match_records_in_the_published_order() {
        let src = "function b() {}\nfunction a(x) { if (x) {} }\n";
        let got = described("a.ts", src);
        let (plain, _) = analyze(b"a.ts", src.as_bytes()).unwrap();
        assert_eq!(
            got.iter().map(|d| d.record.clone()).collect::<Vec<_>>(),
            plain
        );
        let only = describe(b"a.ts", src.as_bytes()).unwrap();
        assert_eq!(
            only,
            got.iter().map(|d| d.descriptor.clone()).collect::<Vec<_>>()
        );
        assert_eq!(joined(&got[0].descriptor), "function b() {}");
        assert_eq!(joined(&got[1].descriptor), "function a(x) { if (x) {} }");
    }

    #[test]
    fn local_functions_in_different_for_of_loops_get_distinct_owners() {
        let src = "function outer() {\n  for (const x of [true]) { const run = () => { return 1; }; }\n  for (const x of [false]) { const run = () => { return 2; }; }\n}\n";
        let got = described("a.ts", src);
        let runs: Vec<_> = got
            .iter()
            .filter(|d| d.descriptor.name.as_deref() == Some("run"))
            .map(|d| scopes(&d.descriptor))
            .collect();
        assert_eq!(runs.len(), 2);
        assert_ne!(runs[0], runs[1]);
    }

    #[test]
    fn for_of_loops_with_different_header_callbacks_keep_distinct_stable_owners() {
        let mk = |n: u32| {
            format!(
                "function outer() {{\n  for (const x of a.filter(function positive(v) {{ return v > 0; }})) {{ function run() {{ return {n}; }} }}\n  for (const x of a.filter(function negative(v) {{ return v < 0; }})) {{ function run() {{ return 2; }} }}\n}}\n"
            )
        };
        let runs = |src: &str| -> Vec<_> {
            described("a.ts", src)
                .iter()
                .filter(|d| d.descriptor.name.as_deref() == Some("run"))
                .map(|d| scopes(&d.descriptor))
                .collect()
        };
        let before = runs(&mk(10));
        assert_eq!(before.len(), 2);
        assert_ne!(before[0], before[1]);
        // Правка тіла колбека в заголовку не змінює ключ області.
        assert_eq!(before, runs(&mk(11)));
    }

    #[test]
    fn renamed_header_callback_stays_in_same_owner() {
        let mk = |n: &str| {
            format!(
                "function outer() {{\n  for (const x of a.filter(function {n}(v) {{ return v > 0; }})) {{ use(x); }}\n}}\n"
            )
        };
        let owner = |src: &str| -> Vec<_> {
            described("a.ts", src)
                .iter()
                .filter(|d| d.descriptor.name.as_deref() != Some("outer"))
                .map(|d| scopes(&d.descriptor))
                .collect()
        };
        let coarse = |v: Vec<Vec<String>>| -> Vec<Vec<String>> {
            v.into_iter()
                .map(|s| {
                    s.into_iter()
                        .map(|n| n.split(HEAD_FINE).next().unwrap_or_default().to_string())
                        .collect()
                })
                .collect()
        };
        let before = owner(&mk("positive"));
        assert_eq!(before.len(), 1);
        // Грубий ключ області не залежить від імені колбека; точний зберігає його.
        assert_eq!(coarse(before.clone()), coarse(owner(&mk("accept"))));
        assert_ne!(before, owner(&mk("accept")));
    }

    #[test]
    fn same_named_members_get_distinct_owners() {
        let src = "class A { m() {} }\nclass B { m() {} }\nconst o1 = { m() {} };\nconst o2 = { m() {} };\nnamespace N { export function m() {} }\n";
        let got = described("a.ts", src);
        let owners: Vec<_> = got.iter().map(|d| scopes(&d.descriptor)).collect();
        assert_eq!(
            owners,
            [
                vec!["Class:A"],
                vec!["Class:B"],
                vec!["Object:o1"],
                vec!["Object:o2"],
                vec!["Module:N"]
            ]
        );
        assert!(got.iter().take(4).all(|d| d.descriptor.kind == "method"));
        assert_eq!(got[4].descriptor.kind, "function");
        // Область не зберігає рядків: вставлення вище власників тексту не змінює.
        let shifted = described("a.ts", &format!("\n\n// c\n{src}"));
        for (a, b) in got.iter().zip(&shifted) {
            assert_eq!(a.descriptor, b.descriptor);
        }
    }

    #[test]
    fn anonymous_containers_keep_role_and_header() {
        let both = described(
            "a.ts",
            "export const h = new class { run() {} }();\nexport default class { run() {} }\n",
        );
        assert_eq!(scopes(&both[0].descriptor), ["AnonymousClass:expression|"]);
        assert_eq!(
            scopes(&both[1].descriptor),
            ["AnonymousClass:export-default|"]
        );
        let src = "export default { m() {} };\nfoo({ m() {} });\nfoo(class extends Base<T> implements I { m() {} });\nfoo(class implements A { m() {} });\nconst K = class { m() {} };\n";
        let got = described("a.ts", src);
        let owners: Vec<_> = got.iter().map(|d| scopes(&d.descriptor)).collect();
        assert_eq!(
            owners,
            [
                vec!["AnonymousObject:export-default|"],
                vec!["AnonymousObject:argument|"],
                vec!["AnonymousClass:argument|extends Base < T > implements I"],
                vec!["AnonymousClass:argument|implements A"],
                vec!["Class:K"]
            ]
        );
        let unnamed = described("a.ts", "export default function () { const h = () => 1; }");
        assert_eq!(
            scopes(&unnamed[1].descriptor),
            ["Anonymous:export-default|"]
        );
        assert_eq!(unnamed[1].descriptor.parent, Some(0));
    }

    #[test]
    fn declaration_text_includes_decorators_modifiers_and_binding() {
        let src = "abstract class C {\n  @dec() @dec2\n  public static async m(a) {}\n  get g() { return 1; }\n  @d() fld = () => 1;\n}\nexport const f = (x: number): number => x;\nexport default function () {}\nexport async function e() {}\n";
        let got = described("a.ts", src);
        let texts: Vec<_> = got.iter().map(|d| joined(&d.descriptor)).collect();
        assert_eq!(
            texts,
            [
                "@dec() @dec2\n  public static async m(a) {}",
                "get g() { return 1; }",
                "@d() fld = () => 1",
                "export const f = (x: number): number => x",
                "export default function () {}",
                "export async function e() {}"
            ]
        );
        let kinds: Vec<_> = got.iter().map(|d| d.descriptor.kind).collect();
        assert_eq!(
            kinds,
            [
                "static-method",
                "get",
                "value",
                "value",
                "function",
                "function"
            ]
        );
        let edited = described("a.ts", &src.replace("@dec2", "@dec3"));
        assert_ne!(edited[0].descriptor.text, got[0].descriptor.text);
        assert_eq!(edited[1].descriptor.text, got[1].descriptor.text);
        let hidden = described("a.ts", &src.replace("export const", "const"));
        assert_ne!(hidden[3].descriptor.text, got[3].descriptor.text);
    }

    #[test]
    fn shared_declaration_isolates_sibling_declarators() {
        let src = "const a = () => 1, b = function () { return 2; };\n";
        let got = described("a.ts", src);
        assert_eq!(joined(&got[0].descriptor), "const a = () => 1");
        assert_eq!(
            joined(&got[1].descriptor),
            "const b = function () { return 2; }"
        );
        let edited = described("a.ts", &src.replace("() => 1", "() => 10"));
        assert_ne!(edited[0].descriptor.text, got[0].descriptor.text);
        assert_eq!(edited[1].descriptor.text, got[1].descriptor.text);
        // Обгортка типу — частина записаного значення.
        let wrapped = described("a.ts", "const f = (() => 1) as T, g = 2;");
        assert_eq!(joined(&wrapped[0].descriptor), "const f = (() => 1) as T");
        // Спільний модифікатор оператора належить кожній прив'язці.
        let shared = "export const f = () => 1, g = () => 2;\n";
        let before = described("a.ts", shared);
        let after = described("a.ts", &shared.replace("export ", ""));
        assert_ne!(before[0].descriptor.text, after[0].descriptor.text);
        assert_ne!(before[1].descriptor.text, after[1].descriptor.text);
        // Додавання сусіднього декларатора не змінює текст першої функції.
        let single = described("a.ts", "export const f = () => 1;\n");
        let pair = described("a.ts", "export const f = () => 1, g = 2;\n");
        assert_eq!(single[0].descriptor.text, pair[0].descriptor.text);
        assert_eq!(single[0].descriptor.masked, pair[0].descriptor.masked);
    }

    #[test]
    fn nested_records_are_markers_and_callbacks_stay_with_owner() {
        let src = "function f() {\n  const h = () => { return 1; };\n  xs.map((y) => y + 1);\n  return h;\n}\n";
        let got = described("a.ts", src);
        assert_eq!(got.len(), 2);
        assert_eq!(got[1].descriptor.parent, Some(0));
        assert_eq!(scopes(&got[1].descriptor), ["Function:f"]);
        assert_eq!(
            joined(&got[0].descriptor),
            "function f() {\n  <nested>;\n  xs.map((y) => y + 1);\n  return h;\n}"
        );
        assert_eq!(joined(&got[1].descriptor), "const h = () => { return 1; }");
        let inner = described("a.ts", &src.replace("return 1", "return 2"));
        assert_eq!(inner[0].descriptor.text, got[0].descriptor.text);
        assert_ne!(inner[1].descriptor.text, got[1].descriptor.text);
        let callback = described("a.ts", &src.replace("y + 1", "y + 2"));
        assert_ne!(callback[0].descriptor.text, got[0].descriptor.text);
        assert_eq!(callback[1].descriptor.text, got[1].descriptor.text);
    }

    #[test]
    fn masked_text_hides_only_the_own_name() {
        let a = described("a.ts", "function one(x) { return x; }");
        let b = described("a.ts", "function two(x) { return x; }");
        assert_ne!(a[0].descriptor.text, b[0].descriptor.text);
        assert_eq!(a[0].descriptor.masked, b[0].descriptor.masked);
        let c = described("a.ts", "const one = (x) => x;");
        let d = described("a.ts", "const two = (x) => x;");
        assert_eq!(c[0].descriptor.masked, d[0].descriptor.masked);
    }

    #[test]
    fn the_path_selects_the_parser_mode_for_identical_bytes() {
        let src = "const f = <T>(() => 1);";
        assert_eq!(described("a.ts", src).len(), 1);
        assert!(describe(b"a.tsx", src.as_bytes()).is_err());
        let decl = "declare function f(): void; export function g() {}";
        assert_eq!(described("a.ts", decl).len(), 1);
        // Файл оголошень не допускає тіл: ті самі байти відхиляються за іншим режимом.
        assert_eq!(
            describe(b"a.d.ts", decl.as_bytes()),
            Err(ScoreError::Syntax)
        );
        assert!(
            describe(b"a.d.ts", b"declare function f(): void;")
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            describe(b"a.d.ts", b"function (").unwrap_err(),
            ScoreError::Syntax
        );
        // Контекст `.tsx`: узагальнена стрілка потребує коми.
        assert_eq!(described("a.tsx", "const G = <T,>(x: T) => x;").len(), 1);
    }

    const CONTROL: &str = "export function pick(items: Item[], limit?: number) {\n  const out = [];\n  for (const item of items) {\n    if (item.ok && item.size > 0) {\n      out.push(item);\n    }\n  }\n  return out.filter((x) => x.size < (limit ?? 10));\n}\nfunction isBig(x: Item) { return x.size > 100 ? 1 : 0; }\nif (flag) start();\n";

    fn owners(path: &str, src: &str) -> (Vec<String>, (u64, u64)) {
        let (records, outside) = analyze(path.as_bytes(), src.as_bytes()).unwrap();
        let rows = records
            .iter()
            .map(|r| {
                format!(
                    "{} {}/{} n{} l{} p{}",
                    r.draft.name.as_deref().unwrap_or("-"),
                    r.cyclomatic,
                    r.cognitive,
                    r.draft.nesting,
                    r.draft.lines,
                    r.draft.params
                )
            })
            .collect();
        (rows, (outside.cyclomatic, outside.cognitive))
    }

    #[test]
    fn control_example_owners_and_file_sums() {
        let (rows, outside) = owners("a.ts", CONTROL);
        assert_eq!(rows, ["pick 6/5 n2 l9 p2", "isBig 2/1 n1 l1 p1"]);
        assert_eq!(outside, (1, 1));
        assert_eq!(
            crate::ts_cyclomatic::score(b"a.ts", CONTROL.as_bytes()),
            Ok(9)
        );
        assert_eq!(
            crate::ts_cognitive::score(b"a.ts", CONTROL.as_bytes()),
            Ok(7)
        );
    }

    #[test]
    fn nested_arrow_owns_its_weight_and_depth() {
        let src = "function f(c, d) {\n  if (c) {\n    const h = () => {\n      if (d) {}\n    };\n  }\n}\n";
        let (rows, outside) = owners("a.ts", src);
        assert_eq!(rows, ["f 2/1 n1 l7 p2", "h 2/3 n1 l3 p0"]);
        assert_eq!(outside, (0, 0));
    }

    #[test]
    fn method_key_and_decorators_belong_to_outer_context_parameters_to_method() {
        let src = "const o = {\n  [a ? 'x' : 'y'](p = b ? 1 : 2) { return 1; },\n};\n";
        let (rows, outside) = owners("a.ts", src);
        // Обчислюваний ключ — зовнішній контекст; ініціалізатор параметра — метод.
        assert_eq!(rows, ["- 2/1 n1 l1 p1"]);
        assert_eq!(outside, (1, 1));
        let src = "class A {\n  @d(a ? 1 : 2) m(p = b ? 1 : 2) { if (p) {} }\n}\n";
        let (rows, outside) = owners("a.ts", src);
        assert_eq!(rows, ["m 3/2 n1 l1 p1"]);
        assert_eq!(outside, (1, 1));
    }

    #[test]
    fn callbacks_inherit_owner_and_depth_else_if_keeps_level() {
        let src = "function f(x) {\n  if (a) {\n    xs.map((y) => y ? 1 : 2);\n  } else if (b) {\n    if (c) {}\n  } else {}\n}\n";
        let (rows, outside) = owners("a.ts", src);
        // `?:` у колбеку й `if` у тілі `else if` лежать на глибині 2; `else if` — на глибині 1.
        assert_eq!(rows[0].split_whitespace().nth(2), Some("n2"));
        assert_eq!(outside, (0, 0));
        let flat = "function f() { if (a) {} else if (b) {} else if (c) {} }";
        assert_eq!(owners("a.ts", flat).0, ["f 4/3 n1 l1 p0"]);
    }

    #[test]
    fn nested_record_has_its_own_maximum() {
        let src = "function f() { if (a) { const g = () => { for (;;) { while (b) {} } }; } }";
        let (rows, _) = owners("a.ts", src);
        assert_eq!(rows[0].split_whitespace().nth(2), Some("n1"));
        assert_eq!(rows[1].split_whitespace().nth(2), Some("n2"));
    }

    #[test]
    fn catch_switch_and_conditions_count_for_depth() {
        let src = "function f() { try {} catch (e) { switch (a) { case 1: x ? 1 : 2; } } }";
        assert_eq!(
            owners("a.ts", src).0[0].split_whitespace().nth(2),
            Some("n3")
        );
        for src in [
            "function f(a) { if (a ? 1 : 2) {} }",
            "function f(a) { for (let i = a ? 1 : 2; ; ) {} }",
            "function f(a) { while (a ? 1 : 2) {} }",
        ] {
            assert_eq!(
                owners("a.ts", src).0[0].split_whitespace().nth(2),
                Some("n2"),
                "{src}"
            );
        }
        let src = "function f(a = b ? 1 : 2) {}";
        assert_eq!(
            owners("a.ts", src).0[0].split_whitespace().nth(2),
            Some("n1")
        );
    }
}
