pub(super) fn resize_direction(
    pos: eframe::egui::Pos2,
    rect: eframe::egui::Rect,
    edge: f32,
) -> Option<eframe::egui::ResizeDirection> {
    use eframe::egui::ResizeDirection::*;
    let west = pos.x <= rect.left() + edge;
    let east = pos.x >= rect.right() - edge;
    let north = pos.y <= rect.top() + edge;
    let south = pos.y >= rect.bottom() - edge;
    match (north, south, west, east) {
        (true, _, true, _) => Some(NorthWest),
        (true, _, _, true) => Some(NorthEast),
        (_, true, true, _) => Some(SouthWest),
        (_, true, _, true) => Some(SouthEast),
        (true, _, _, _) => Some(North),
        (_, true, _, _) => Some(South),
        (_, _, true, _) => Some(West),
        (_, _, _, true) => Some(East),
        _ => None,
    }
}
