use super::*;

#[test]
fn a_coordinate_rounds_to_the_nearest_pixel() {
    assert_eq!(screen_coordinate(10.4), 10);
    assert_eq!(screen_coordinate(10.5), 11);
    assert_eq!(screen_coordinate(-10.6), -11);
}

#[test]
fn an_unrepresentable_coordinate_saturates() {
    assert_eq!(screen_coordinate(f64::NAN), 0);
    assert_eq!(screen_coordinate(1e12), i32::MAX);
    assert_eq!(screen_coordinate(-1e12), i32::MIN);
}
