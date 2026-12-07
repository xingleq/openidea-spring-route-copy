use tree_sitter::{Node, Parser};

const SPRING: &str = "org.springframework.web.bind.annotation.";
const MAPPINGS: &[&str] = &[
    "RequestMapping",
    "GetMapping",
    "PostMapping",
    "PutMapping",
    "PatchMapping",
    "DeleteMapping",
];
const NO_METHOD: &str = "Place the caret inside a Spring-mapped Java method.";
const LITERAL_ONLY: &str =
    "This route uses a constant or expression. Only literal paths can be copied.";
type RouteResult<T> = Result<T, &'static str>;

fn children(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|n| !n.is_extra())
        .collect::<Vec<_>>()
        .into_iter()
}

fn text<'a>(node: Node<'_>, source: &'a str) -> &'a str {
    &source[node.byte_range()]
}

fn type_declaration(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "class_declaration" | "record_declaration" | "interface_declaration" | "enum_declaration"
    )
}

fn imports(root: Node<'_>, source: &str) -> Vec<String> {
    children(root)
        .filter(|n| n.kind() == "import_declaration")
        .filter_map(|n| {
            let path =
                children(n).find(|c| matches!(c.kind(), "scoped_identifier" | "identifier"))?;
            let mut value = text(path, source).to_owned();
            if children(n).any(|c| c.kind() == "asterisk") {
                value.push_str(".*");
            }
            Some(value)
        })
        .collect()
}

fn spring_mapping(name: &str, imports: &[String]) -> bool {
    let short = name.rsplit('.').next().unwrap_or(name);
    if !MAPPINGS.contains(&short) {
        return false;
    }
    let full = format!("{SPRING}{short}");
    if name.contains('.') {
        return name == full;
    }
    if let Some(explicit) = imports.iter().find(|i| i.rsplit('.').next() == Some(short)) {
        return explicit == &full;
    }
    imports
        .iter()
        .any(|i| i == "org.springframework.web.bind.annotation.*")
}

fn string_value(raw: &str) -> RouteResult<String> {
    let inner = raw
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .ok_or(LITERAL_ONLY)?;
    let mut value = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            value.push(c);
            continue;
        }
        value.push(match chars.next() {
            Some('\\') => '\\',
            Some('"') => '"',
            Some('\'') => '\'',
            Some('s') => ' ',
            _ => return Err("The path contains an unsupported Java escape."),
        });
    }
    Ok(value)
}

fn values(node: Node<'_>, source: &str) -> RouteResult<Vec<String>> {
    match node.kind() {
        "string_literal" => Ok(vec![string_value(text(node, source))?]),
        "element_value_array_initializer" => {
            let mut paths = Vec::new();
            for entry in children(node) {
                paths.extend(values(entry, source)?);
            }
            Ok(paths)
        }
        _ => Err(LITERAL_ONLY),
    }
}

fn paths(annotation: Node<'_>, source: &str) -> RouteResult<Vec<String>> {
    let mut result = None;
    if let Some(args) = annotation.child_by_field_name("arguments") {
        for arg in children(args) {
            let value = if arg.kind() == "element_value_pair" {
                let key = arg
                    .child_by_field_name("key")
                    .ok_or("Incomplete annotation.")?;
                if !matches!(text(key, source), "value" | "path") {
                    continue;
                }
                arg.child_by_field_name("value")
                    .ok_or("Incomplete mapping path.")?
            } else {
                arg
            };
            if result.is_some() {
                return Err("The mapping contains more than one path attribute.");
            }
            result = Some(values(value, source)?);
        }
    }
    Ok(result
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| vec![String::new()]))
}

fn mapping_annotation<'a>(
    decl: Node<'a>,
    source: &str,
    imports: &[String],
) -> RouteResult<Option<Node<'a>>> {
    let Some(mods) = children(decl).find(|n| n.kind() == "modifiers") else {
        return Ok(None);
    };
    let mut result = None;
    for annotation in
        children(mods).filter(|n| matches!(n.kind(), "annotation" | "marker_annotation"))
    {
        let Some(name) = annotation.child_by_field_name("name") else {
            continue;
        };
        if !spring_mapping(text(name, source), imports) {
            continue;
        }
        if annotation.has_error() {
            return Err("The mapping annotation is incomplete.");
        }
        if result.is_some() {
            return Err("The declaration has multiple mapping annotations.");
        }
        result = Some(annotation);
    }
    Ok(result)
}

fn combine(prefix: &str, suffix: &str) -> String {
    let mut path = String::from("/");
    if suffix.is_empty() {
        path.push_str(prefix.trim_start_matches('/'));
    } else {
        let prefix = prefix.trim_matches('/');
        if !prefix.is_empty() {
            path.push_str(prefix);
            path.push('/');
        }
        path.push_str(suffix.trim_start_matches('/'));
    }
    path
}

fn parse(source: &str) -> RouteResult<tree_sitter::Tree> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_java::LANGUAGE.into())
        .map_err(|_| "Cannot load the Java grammar.")?;
    parser
        .parse(source, None)
        .ok_or("Cannot parse this Java document.")
}

/// Visit type members, skipping method bodies, fields and their initializers.
/// Each position points at the @ of the mapping, not the method's first annotation.
pub fn markers(source: &str) -> Vec<(u32, usize)> {
    if !source.contains("Mapping") {
        return Vec::new();
    }
    let Ok(tree) = parse(source) else {
        return Vec::new();
    };
    let root = tree.root_node();
    let imports = imports(root, source);
    let mut types: Vec<_> = children(root).filter(|n| type_declaration(*n)).collect();
    let mut result = Vec::new();
    while let Some(owner) = types.pop() {
        let Some(body) = owner.child_by_field_name("body") else {
            continue;
        };
        for member in children(body) {
            if type_declaration(member) {
                types.push(member);
            } else if member.kind() == "method_declaration"
                && let Ok(Some(mapping)) = mapping_annotation(member, source, &imports)
            {
                result.push((mapping.start_position().row as u32, mapping.start_byte()));
            }
        }
    }
    result.sort_unstable();
    result
}

pub fn at(source: &str, caret: usize) -> RouteResult<Vec<String>> {
    let tree = parse(source)?;
    let root = tree.root_node();
    let mut node = root
        .descendant_for_byte_range(caret, caret)
        .ok_or(NO_METHOD)?;
    while node.kind() != "method_declaration" {
        if type_declaration(node) {
            return Err(NO_METHOD);
        }
        node = node.parent().ok_or(NO_METHOD)?;
    }
    let imports = imports(root, source);
    let suffixes = paths(
        mapping_annotation(node, source, &imports)?.ok_or(NO_METHOD)?,
        source,
    )?;
    let owner = node
        .parent()
        .and_then(|body| body.parent())
        .filter(|n| type_declaration(*n))
        .ok_or(NO_METHOD)?;
    let prefixes = mapping_annotation(owner, source, &imports)?
        .map(|annotation| paths(annotation, source))
        .transpose()?
        .unwrap_or_else(|| vec![String::new()]);
    let mut routes = Vec::new();
    for prefix in &prefixes {
        for suffix in &suffixes {
            let route = combine(prefix, suffix);
            if !routes.contains(&route) {
                routes.push(route);
            }
        }
    }
    Ok(routes)
}
