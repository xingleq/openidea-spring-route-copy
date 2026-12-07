use super::*;
use openidea_plugin::{mock::MockHost, text::position};

const IMPORT: &str = "import org.springframework.web.bind.annotation.*;\r\n";

fn lookup(snippet: &str) -> Result<Vec<String>, &'static str> {
    let source = format!("{IMPORT}{snippet}");
    let caret = source.find('|').unwrap();
    routes::at(&source.replacen('|', "", 1), caret)
}

#[test]
fn annotation_signature_and_body() {
    for marker in ["@PostMapping", "handle", "return"] {
        let java = format!(
            "{IMPORT}@RequestMapping(\"/v1/\") class C {{\r\n @PostMapping(path=\"/users/{{id}}\") String handle() {{ /* 中文 */ return \"ok\"; }} }}"
        );
        assert_eq!(
            routes::at(&java, java.find(marker).unwrap()).unwrap(),
            ["/v1/users/{id}"]
        );
    }
}

#[test]
fn multiple_paths_ignore_nonpath_attributes() {
    let routes = lookup(
        r#"@RequestMapping({"/v1","/v2"}) class C {
        @GetMapping(produces="application/json", path = {"items","/items", "orders/"})
        String |list() { return ""; }
    }"#,
    )
    .unwrap();
    assert_eq!(
        routes,
        ["/v1/items", "/v1/orders/", "/v2/items", "/v2/orders/"]
    );
}

#[test]
fn mappings_and_empty_paths() {
    for name in [
        "GetMapping",
        "PostMapping",
        "PutMapping",
        "DeleteMapping",
        "PatchMapping",
        "RequestMapping",
    ] {
        let code = format!("class C {{ @{name}(value=\"thing\") void |run() {{}} }}");
        assert_eq!(lookup(&code).unwrap(), ["/thing"]);
    }
    assert_eq!(
        lookup("@RequestMapping(\"/root/\") interface C { @GetMapping void |get(); }").unwrap(),
        ["/root/"]
    );
    assert_eq!(
        lookup("class C { @GetMapping(params=\"mode=all\") void |get() {} }").unwrap(),
        ["/"]
    );
}

#[test]
fn enclosing_type_and_unmapped_methods() {
    let code = r#"@RequestMapping("/outer") class A {
        @RequestMapping("/inner") static class B {
            @GetMapping("/view") String view() { return "|}"; }
        }
    }"#;
    assert_eq!(lookup(code).unwrap(), ["/inner/view"]);
    assert!(lookup("class C { @GetMapping(\"/x\") void a() {} void |b() {} }").is_err());
    assert!(lookup("class C { /* @GetMapping(\"/x\") */ void |b() {} }").is_err());
    assert!(lookup("class C { |int f; @GetMapping void a() {} }").is_err());
}

#[test]
fn constants_are_not_silently_truncated() {
    assert!(lookup("class C { @GetMapping(ROOT + \"/child\") void |m() {} }").is_err());
    assert!(lookup("@RequestMapping(ROOT) class C { @GetMapping void |m() {} }").is_err());
}

#[test]
fn qualified_imports_and_annotation_name_collisions() {
    let src =
        "class A { @org.springframework.web.bind.annotation.GetMapping(\"/ok\") void run() {} }";
    assert_eq!(routes::at(src, src.find("run").unwrap()).unwrap(), ["/ok"]);
    let src = "import custom.GetMapping; class C { @GetMapping(\"/no\") void run() {} }";
    assert!(routes::at(src, src.find("run").unwrap()).is_err());
}

#[test]
fn command_uses_utf16_and_unsaved_document() {
    let host = MockHost::install().with_capabilities(&["editor.read", "clipboard"]);
    let src = format!(
        "{IMPORT}class C {{ String msg=\"中文😀\"; @GetMapping(\"/draft\") void now() {{}} }}"
    );
    let pos = position(&src, src.find("now").unwrap());
    host.open_editor(
        "/project/C.java",
        "java",
        &src,
        &[(pos.line, pos.character, pos.line, pos.character)],
    );
    SpringRouteCopy
        .run_command("copy-route", &host.invocation(), None)
        .unwrap();
    assert_eq!(host.clipboard().as_deref(), Some("/draft"));
}

#[test]
fn choice_cancellation_and_failure_preserve_clipboard() {
    let host = MockHost::install().with_capabilities(&["editor.read", "clipboard"]);
    let src = format!("{IMPORT}class C {{ @GetMapping({{\"/one\", \"/two\"}}) void run() {{}} }}");
    let pos = position(&src, src.find("run").unwrap());
    host.open_editor(
        "C.java",
        "java",
        &src,
        &[(pos.line, pos.character, pos.line, pos.character)],
    );
    host.set_clipboard(Some("keep"), None);
    host.answer_next_prompt(None);
    SpringRouteCopy
        .run_command("copy-route", &host.invocation(), None)
        .unwrap();
    assert_eq!(host.clipboard().as_deref(), Some("keep"));
    host.answer_next_prompt(Some(&["/two"]));
    SpringRouteCopy
        .run_command("copy-route", &host.invocation(), None)
        .unwrap();
    assert_eq!(host.clipboard().as_deref(), Some("/two"));
    host.open_editor("C.java", "java", &src, &[(0, 0, 0, 0)]);
    assert!(
        SpringRouteCopy
            .run_command("copy-route", &host.invocation(), None)
            .is_err()
    );
    assert_eq!(host.clipboard().as_deref(), Some("/two"));
}
#[test]
fn gutter_click_uses_mapping_line_even_with_no_caret_selection() {
    let src = format!(
        "{IMPORT}@RequestMapping(\"/api\") class C {{\n  @Deprecated\n  @PostMapping(\n    \"/start\")\n  void first() {{}}\n  @GetMapping(\"/end\") void second() {{}}\n}}"
    );
    let host = MockHost::install().with_capabilities(&["editor.read", "clipboard"]);
    host.open_editor("C.java", "java", &src, &[]);
    let doc = host.invocation().editor().unwrap().document().unwrap();
    let actions = SpringRouteCopy.gutter_actions(&Document {
        path: "C.java".into(),
        language: "java".into(),
        text: src.clone(),
        version: doc.version,
    });
    assert_eq!(actions.iter().map(|a| a.line).collect::<Vec<_>>(), [3, 6]);
    for (action, path) in actions.iter().zip(["/api/start", "/api/end"]) {
        assert_eq!(action.icon.as_deref(), Some("copy"));
        SpringRouteCopy
            .run_command(
                &action.command,
                &host.invocation(),
                action.argument.as_deref(),
            )
            .unwrap();
        assert_eq!(host.clipboard().as_deref(), Some(path));
    }
    let stale = format!("{}:0", doc.version + 1);
    assert!(
        SpringRouteCopy
            .run_command("copy-route", &host.invocation(), Some(&stale))
            .is_err()
    );
    assert_eq!(host.clipboard().as_deref(), Some("/api/end"));
}

#[test]
fn marker_skips_foreign_annotations_and_visits_nested_controllers() {
    let src = "import other.GetMapping; class Outer { @GetMapping void skip() {}\nclass Inner {\n@org.springframework.web.bind.annotation.PostMapping void copy() {} } }";
    assert_eq!(routes::markers(src), [(2, src.find("@org.").unwrap())]);
}
