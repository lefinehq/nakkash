use serde_json::json;

use super::frames;

#[test]
fn a_scene_is_judged_on_its_first_middle_and_last_frames() {
    let scene = |dur: &str| json!({"nakkash": 1, "dur": dur, "layers": []});
    assert_eq!(frames(&scene("10f")), vec![0, 4, 9]);
    assert_eq!(frames(&scene("1f")), vec![0]);
    assert_eq!(frames(&json!({"not": "a scene"})), vec![0]);
}
