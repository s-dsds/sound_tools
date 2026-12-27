//! `hum tools`: the list, and one tool explained.

mod common;

use common::Home;
use hum_ops::Toolbox;

#[test]
fn the_list_begins_with_the_instructions_and_names_every_tool() {
    let list = Home::new().hum(&["tools"]);
    assert_eq!((list.code, list.err.as_str()), (0, ""));
    assert!(list.out.starts_with(hum::remote::instructions()), "{}", list.out);
    for tool in Toolbox::new().tools() {
        assert!(list.out.contains(&format!("\n  {} ", tool.name)), "{} is not in {}", tool.name, list.out);
    }
}

#[test]
fn one_tool_is_explained_with_all_its_arguments() {
    let home = Home::new();
    for tool in Toolbox::new().tools() {
        let told = home.hum(&["tools", tool.name]);
        assert_eq!((told.code, told.err.as_str()), (0, ""), "{}", tool.name);
        assert!(told.out.contains(&tool.description), "{}", told.out);
        for name in tool.schema["properties"].as_object().into_iter().flat_map(|all| all.keys()) {
            assert!(told.out.contains(&format!("\n  {name} (")), "{name} is not in {}", told.out);
        }
    }
}

#[test]
fn an_unknown_tool_is_a_failure_that_says_where_the_names_are() {
    let told = Home::new().hum(&["tools", "no_such_tool"]);
    assert_eq!((told.code, told.out.as_str()), (1, ""));
    assert_eq!(told.err, "hum tools: there is no tool \"no_such_tool\". \"hum tools\" lists those there are.\n");
}
