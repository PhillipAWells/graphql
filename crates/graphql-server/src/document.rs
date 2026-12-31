//! Checks on a document before the library validates it.
//!
//! `async-graphql` walks a document with fragments expanded and clones variable
//! values before and while it applies its own limits, synchronously, so no
//! timeout can stop it. Everything here costs no more than the limits allow.

use std::collections::{HashMap, HashSet};

use async_graphql::{
    Name, Pos, Positioned, Request, ServerError, ServerResult, Value,
    parser::types::{
        BaseType, Directive, ExecutableDocument, Field, FragmentDefinition, OperationType,
        Selection, SelectionSet,
    },
    registry::Registry,
};

use crate::Limits;

/// What one value costs apart from its text.
const VALUE_BYTES: usize = 16;

pub(crate) fn check(
    registry: &Registry,
    request: &mut Request,
    limits: &Limits,
) -> ServerResult<()> {
    scan(&request.query, limits.max_nesting)?;
    let variables = request
        .variables
        .iter()
        .map(|(name, value)| (name.to_string(), weight(value)))
        .collect();
    // The library quotes it in full when the document has no such operation.
    if let Some(name) = &request.operation_name
        && name.len() > limits.max_name_length
    {
        return Err(exceeded("A name is too long", limits.max_name_length, None));
    }
    let document = request.parsed_query()?;

    if document.operations.iter().count() > limits.max_operations {
        return Err(exceeded(
            "The document has too many operations",
            limits.max_operations,
            None,
        ));
    }
    if document.fragments.len() > limits.max_fragments {
        return Err(exceeded(
            "The document has too many fragments",
            limits.max_fragments,
            None,
        ));
    }

    let mut walk = Walk {
        document,
        limits,
        variables,
        fragments: HashMap::new(),
    };
    walk.variable_definitions(registry)?;
    walk.measure_document()?;

    // Only now is the document known to be small enough to compare its fields.
    for (_, operation) in document.operations.iter() {
        conflicts(document, &operation.node.selection_set)?;
    }
    for fragment in document.fragments.values() {
        conflicts(document, &fragment.node.selection_set)?;
    }
    Ok(())
}

fn error(message: impl Into<String>, pos: Option<Pos>) -> ServerError {
    ServerError::new(message, pos)
}

fn exceeded(what: &str, limit: usize, pos: Option<Pos>) -> ServerError {
    error(format!("{what} (limit `{limit}`)."), pos)
}

/// Refuses brackets that nest deeper than `limit` outside strings and
/// comments, before parsing: the parser recurses into them without a limit of
/// its own. Strings and comments end where the grammar of the parser ends them.
fn scan(query: &str, limit: usize) -> ServerResult<()> {
    const BLOCK: &[u8] = br#"""""#;
    const ESCAPED_BLOCK: &[u8] = br#"\""""#;

    let bytes = query.as_bytes();
    let mut depth = 0_usize;
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'{' | b'[' | b'(' => {
                depth += 1;
                if depth > limit {
                    let what = "The query is nested too deeply in brackets";
                    return Err(exceeded(what, limit, None));
                }
            }
            b'}' | b']' | b')' => depth = depth.saturating_sub(1),
            b'#' => {
                while at < bytes.len() && !matches!(bytes[at], b'\n' | b'\r') {
                    at += 1;
                }
                continue;
            }
            b'"' if bytes[at..].starts_with(BLOCK) => {
                let mut end = at + BLOCK.len();
                while end < bytes.len() && !bytes[end..].starts_with(BLOCK) {
                    end += if bytes[end..].starts_with(ESCAPED_BLOCK) {
                        ESCAPED_BLOCK.len()
                    } else {
                        1
                    };
                }
                // The parser would read `""` and go on, and looking for the
                // end of each such start again would cost quadratic time.
                if end >= bytes.len() {
                    return Err(error("A block string is not terminated.", None));
                }
                at = end + BLOCK.len();
                continue;
            }
            b'"' => {
                at += 1;
                while at < bytes.len() && !matches!(bytes[at], b'"' | b'\n' | b'\r') {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
            }
            _ => {}
        }
        at += 1;
    }
    Ok(())
}

/// An estimate of the memory that one copy of a value takes.
fn weight(value: &Value) -> usize {
    let content = match value {
        Value::String(text) => text.len(),
        Value::Enum(name) => name.len(),
        Value::Binary(bytes) => bytes.len(),
        Value::List(values) => values.iter().map(weight).sum(),
        Value::Object(fields) => fields
            .iter()
            .map(|(name, value)| name.len() + weight(value))
            .sum(),
        // Of any length with the `arbitrary_precision` feature of `serde_json`.
        Value::Number(number) => number.to_string().len(),
        Value::Null | Value::Boolean(_) => 0,
    };
    VALUE_BYTES + content
}

/// The size of a selection set with its fragments expanded.
#[derive(Debug, Clone, Copy, Default)]
struct Size {
    /// Fields, spreads, inline fragments, directives and variable uses.
    selections: usize,
    /// Argument values, with variables substituted.
    bytes: usize,
    /// Levels of selection sets below this one.
    height: usize,
    /// Fields that belong to this set itself, through fragments too.
    roots: usize,
}

impl Size {
    fn add(&mut self, other: Self) {
        self.selections = self.selections.saturating_add(other.selections);
        self.bytes = self.bytes.saturating_add(other.bytes);
    }
}

struct Walk<'a> {
    document: &'a ExecutableDocument,
    limits: &'a Limits,
    /// The largest value each variable name can stand for.
    variables: HashMap<String, usize>,
    /// Measured fragments; `None` while one is being measured.
    fragments: HashMap<&'a str, Option<Size>>,
}

impl<'a> Walk<'a> {
    fn name(&self, name: &str, pos: Pos) -> ServerResult<()> {
        if name.len() > self.limits.max_name_length {
            return Err(exceeded(
                "A name is too long",
                self.limits.max_name_length,
                Some(pos),
            ));
        }
        Ok(())
    }

    fn variable_definitions(&mut self, registry: &Registry) -> ServerResult<()> {
        for (name, operation) in self.document.operations.iter() {
            if let Some(name) = name {
                self.name(name, operation.pos)?;
            }
            let definitions = &operation.node.variable_definitions;
            if definitions.len() > self.limits.max_variables {
                return Err(exceeded(
                    "The operation has too many variables",
                    self.limits.max_variables,
                    Some(operation.pos),
                ));
            }
            for definition in definitions {
                let variable = &definition.node.name;
                self.name(&variable.node, variable.pos)?;

                // The library panics on a list of a type it does not know.
                let mut base = &definition.node.var_type.node.base;
                while let BaseType::List(inner) = base {
                    base = &inner.base;
                }
                if let BaseType::Named(type_name) = base {
                    self.name(type_name, definition.pos)?;
                    if !registry.types.contains_key(type_name.as_str()) {
                        return Err(error(
                            format!("Unknown type \"{type_name}\""),
                            Some(definition.pos),
                        ));
                    }
                }

                if let Some(default) = &definition.node.default_value {
                    let size = weight(&default.node);
                    let known = self.variables.entry(variable.node.to_string()).or_default();
                    *known = size.max(*known);
                }
            }
        }
        Ok(())
    }

    /// Bounds the sum over every definition, each with its fragments expanded.
    fn measure_document(&mut self) -> ServerResult<()> {
        let document = self.document;
        let mut total = Size::default();

        for (_, operation) in document.operations.iter() {
            let operation_node = &operation.node;
            self.directives(&operation_node.directives, &mut total)?;
            for definition in &operation_node.variable_definitions {
                self.directives(&definition.node.directives, &mut total)?;
            }
            let size = self.selection_set(&operation_node.selection_set, 0)?;
            if operation_node.ty == OperationType::Subscription && size.roots != 1 {
                // An unknown fragment may be why there is no field.
                let unknown =
                    operation_node
                        .selection_set
                        .node
                        .items
                        .iter()
                        .find_map(|selection| match &selection.node {
                            Selection::FragmentSpread(spread) => {
                                let name = &spread.node.fragment_name.node;
                                (!document.fragments.contains_key(name)).then_some(name)
                            }
                            _ => None,
                        });
                let message = match unknown {
                    Some(name) if size.roots == 0 => format!("Unknown fragment: \"{name}\""),
                    _ => "A subscription must select exactly one root field.".to_owned(),
                };
                return Err(error(message, Some(operation.pos)));
            }
            total.add(size);
            self.within(total, operation.pos)?;
        }

        for (name, fragment) in &document.fragments {
            self.name(name, fragment.pos)?;
            self.name(&fragment.node.type_condition.node.on.node, fragment.pos)?;
            let size = self.fragment(name, fragment, 0)?;
            total.add(size);
            self.within(total, fragment.pos)?;
        }
        Ok(())
    }

    fn within(&self, size: Size, pos: Pos) -> ServerResult<()> {
        if size.selections > self.limits.max_selections {
            return Err(exceeded(
                "The query has too many selections, with fragments expanded",
                self.limits.max_selections,
                Some(pos),
            ));
        }
        if size.bytes > self.limits.max_input_bytes {
            return Err(exceeded(
                "The argument values are too large, counted once for each use, in bytes",
                self.limits.max_input_bytes,
                Some(pos),
            ));
        }
        Ok(())
    }

    fn too_deep(&self, pos: Pos) -> ServerError {
        // The wording of the library, whose own check comes too late.
        error(
            format!(
                "The recursion depth of the query cannot be greater than `{}`",
                self.limits.max_recursion
            ),
            Some(pos),
        )
    }

    fn fragment(
        &mut self,
        name: &'a Name,
        fragment: &'a Positioned<FragmentDefinition>,
        level: usize,
    ) -> ServerResult<Size> {
        match self.fragments.get(name.as_str()) {
            Some(Some(size)) => {
                let size = *size;
                if level.saturating_add(size.height) > self.limits.max_recursion {
                    return Err(self.too_deep(fragment.pos));
                }
                Ok(size)
            }
            Some(None) => Err(error(
                format!("Cannot spread fragment \"{name}\""),
                Some(fragment.pos),
            )),
            None => {
                self.fragments.insert(name.as_str(), None);
                let mut size = self.selection_set(&fragment.node.selection_set, level)?;
                // The library reports these for each operation that reaches them.
                self.directives(&fragment.node.directives, &mut size)?;
                self.fragments.insert(name.as_str(), Some(size));
                Ok(size)
            }
        }
    }

    /// Recurses at most `max_recursion` levels.
    fn selection_set(
        &mut self,
        set: &'a Positioned<SelectionSet>,
        level: usize,
    ) -> ServerResult<Size> {
        if level > self.limits.max_recursion {
            return Err(self.too_deep(set.pos));
        }
        let mut size = Size::default();
        for selection in &set.node.items {
            size.selections = size.selections.saturating_add(1);
            let below = match &selection.node {
                Selection::Field(field) => {
                    self.field(field, &mut size)?;
                    size.roots = size.roots.saturating_add(1);
                    let children = &field.node.selection_set;
                    if children.node.items.is_empty() {
                        None
                    } else {
                        Some(self.selection_set(children, level + 1)?)
                    }
                }
                Selection::InlineFragment(inline) => {
                    if let Some(condition) = &inline.node.type_condition {
                        self.name(&condition.node.on.node, condition.pos)?;
                    }
                    self.directives(&inline.node.directives, &mut size)?;
                    let below = self.selection_set(&inline.node.selection_set, level + 1)?;
                    size.roots = size.roots.saturating_add(below.roots);
                    Some(below)
                }
                Selection::FragmentSpread(spread) => {
                    let name = &spread.node.fragment_name;
                    self.name(&name.node, name.pos)?;
                    self.directives(&spread.node.directives, &mut size)?;
                    // An unknown fragment is left to the library to report.
                    match self.document.fragments.get_key_value(&name.node) {
                        Some((name, fragment)) => {
                            let below = self.fragment(name, fragment, level + 1)?;
                            size.roots = size.roots.saturating_add(below.roots);
                            Some(below)
                        }
                        None => None,
                    }
                }
            };
            if let Some(below) = below {
                size.add(below);
                size.height = size.height.max(below.height + 1);
            }
            self.within(size, selection.pos)?;
        }
        Ok(size)
    }

    fn field(&self, field: &Positioned<Field>, size: &mut Size) -> ServerResult<()> {
        let Field {
            alias,
            name,
            arguments,
            directives,
            ..
        } = &field.node;
        if let Some(alias) = alias {
            self.name(&alias.node, alias.pos)?;
        }
        self.name(&name.node, name.pos)?;
        self.argument_names(&name.node, arguments.iter().map(|(name, _)| name))?;
        for (_, value) in arguments {
            // A copy with the variables left out, to count them as they are met.
            let literal = value
                .node
                .clone()
                .into_const_with(|variable| self.variable(&variable, value.pos, size))?;
            size.bytes = size.bytes.saturating_add(weight(&literal));
        }
        self.directives(directives, size)
    }

    fn directives(
        &self,
        directives: &[Positioned<Directive>],
        size: &mut Size,
    ) -> ServerResult<()> {
        for directive in directives {
            let Directive { name, arguments } = &directive.node;
            size.selections = size.selections.saturating_add(1);
            self.name(&name.node, name.pos)?;
            self.argument_names(&name.node, arguments.iter().map(|(name, _)| name))?;
            for (_, value) in arguments {
                let literal = value
                    .node
                    .clone()
                    .into_const_with(|variable| self.variable(&variable, value.pos, size))?;
                size.bytes = size.bytes.saturating_add(weight(&literal));
            }
        }
        Ok(())
    }

    /// Counts one use of a variable. Uses are selections too: the library can
    /// report an error for each one in each operation.
    fn variable(&self, name: &str, pos: Pos, size: &mut Size) -> ServerResult<Value> {
        self.name(name, pos)?;
        let weight = self.variables.get(name).copied().unwrap_or(VALUE_BYTES);
        size.selections = size.selections.saturating_add(1);
        size.bytes = size.bytes.saturating_add(weight);
        Ok(Value::Null)
    }

    /// Too many or repeated names make the library report errors without end.
    fn argument_names<'n>(
        &self,
        owner: &str,
        names: impl ExactSizeIterator<Item = &'n Positioned<Name>>,
    ) -> ServerResult<()> {
        if names.len() > self.limits.max_arguments {
            return Err(exceeded(
                &format!("There are too many arguments on \"{owner}\""),
                self.limits.max_arguments,
                None,
            ));
        }
        let mut seen = HashSet::with_capacity(names.len());
        for name in names {
            self.name(&name.node, name.pos)?;
            if !seen.insert(name.node.as_str()) {
                return Err(error(
                    format!("There can only be one argument named \"{}\"", name.node),
                    Some(name.pos),
                ));
            }
        }
        Ok(())
    }
}

/// The rule "overlapping fields can be merged" of the library, stopping at the
/// first conflict: the library reports every one, and there can be millions.
fn conflicts<'a>(
    document: &'a ExecutableDocument,
    set: &'a Positioned<SelectionSet>,
) -> ServerResult<()> {
    Outputs {
        document,
        fields: HashMap::new(),
        visited: HashSet::new(),
    }
    .collect(None, set)?;

    for selection in &set.node.items {
        match &selection.node {
            Selection::Field(field) => conflicts(document, &field.node.selection_set)?,
            Selection::InlineFragment(inline) => {
                conflicts(document, &inline.node.selection_set)?;
            }
            Selection::FragmentSpread(_) => {}
        }
    }
    Ok(())
}

struct Outputs<'a> {
    document: &'a ExecutableDocument,
    fields: HashMap<(Option<&'a str>, &'a str), &'a Positioned<Field>>,
    visited: HashSet<&'a str>,
}

impl<'a> Outputs<'a> {
    fn collect(
        &mut self,
        on_type: Option<&'a str>,
        set: &'a Positioned<SelectionSet>,
    ) -> ServerResult<()> {
        for selection in &set.node.items {
            match &selection.node {
                Selection::Field(field) => self.add(on_type, field)?,
                Selection::InlineFragment(inline) => {
                    let on_type = inline
                        .node
                        .type_condition
                        .as_ref()
                        .map(|condition| condition.node.on.node.as_str());
                    self.collect(on_type, &inline.node.selection_set)?;
                }
                Selection::FragmentSpread(spread) => {
                    let name = &spread.node.fragment_name.node;
                    if let Some(fragment) = self.document.fragments.get(name)
                        && self.visited.insert(name.as_str())
                    {
                        let on_type = fragment.node.type_condition.node.on.node.as_str();
                        self.collect(Some(on_type), &fragment.node.selection_set)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn add(&mut self, on_type: Option<&'a str>, field: &'a Positioned<Field>) -> ServerResult<()> {
        let output = field.node.response_key().node.as_str();
        let Some(previous) = self.fields.get(&(on_type, output)) else {
            self.fields.insert((on_type, output), field);
            return Ok(());
        };
        let conflict = |reason: String| {
            let mut error = error(
                format!(
                    "Fields \"{output}\" conflict because {reason}. Use different aliases on the \
                     fields to fetch both if this was intentional."
                ),
                Some(previous.pos),
            );
            error.locations.push(field.pos);
            error
        };
        let (first, second) = (&previous.node.name.node, &field.node.name.node);
        if first != second {
            return Err(conflict(format!(
                "\"{first}\" and \"{second}\" are different fields"
            )));
        }
        let same_arguments = previous.node.arguments.len() == field.node.arguments.len()
            && previous
                .node
                .arguments
                .iter()
                .all(|(name, value)| field.node.get_argument(&name.node) == Some(value));
        if !same_arguments {
            return Err(conflict("they have differing arguments".to_owned()));
        }
        Ok(())
    }
}
