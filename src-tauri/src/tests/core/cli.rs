use super::*;

#[test]
fn reads_space_separated_launch_argument() {
    assert_eq!(
        launch_instance_id(["cubiclauncher", "--launch", "uuid-1"]),
        Some("uuid-1".to_string())
    );
}

#[test]
fn reads_equals_separated_launch_argument() {
    assert_eq!(
        launch_instance_id(["cubiclauncher", "--launch=uuid-2"]),
        Some("uuid-2".to_string())
    );
}

#[test]
fn ignores_the_executable_and_unrelated_arguments() {
    assert_eq!(
        launch_instance_id(["/usr/bin/cubiclauncher", "--verbose", "--launch", "uuid-3"]),
        Some("uuid-3".to_string())
    );
    assert_eq!(launch_instance_id(["cubiclauncher", "--verbose"]), None);
}

#[test]
fn ignores_empty_values() {
    assert_eq!(launch_instance_id(["cubiclauncher", "--launch"]), None);
    assert_eq!(launch_instance_id(["cubiclauncher", "--launch="]), None);
}
