#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    pub y: i32,
    pub height: i32,
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub width: i32,
    pub cards: Vec<Card>,
    pub preferences_y: i32,
    pub activity_y: i32,
    pub content_height: i32,
    pub stacked: bool,
}

impl Layout {
    pub fn new(width: i32, displays: usize, preferences: bool, activity: bool) -> Self {
        let width = width.max(480);
        let stacked = width < 660;
        let protection_height = 244 + displays.min(8) as i32 * 32 + if stacked { 64 } else { 0 };
        let preferences_y = 242 + protection_height + 16;
        let preferences_height = if preferences { 312 } else { 58 };
        let activity_y = preferences_y + preferences_height + 12;
        let activity_height = if activity { 560 } else { 58 };
        Self {
            width,
            cards: vec![
                Card {
                    y: 100,
                    height: 126,
                },
                Card {
                    y: 242,
                    height: protection_height,
                },
                Card {
                    y: preferences_y,
                    height: preferences_height,
                },
                Card {
                    y: activity_y,
                    height: activity_height,
                },
            ],
            preferences_y,
            activity_y,
            content_height: activity_y + activity_height + 24,
            stacked,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expanded_sections_and_display_rows_never_overlap() {
        for width in [480, 540, 659, 660, 780, 1400] {
            for displays in 0..=8 {
                for preferences in [false, true] {
                    for activity in [false, true] {
                        let layout = Layout::new(width, displays, preferences, activity);
                        for pair in layout.cards.windows(2) {
                            assert!(pair[0].y + pair[0].height < pair[1].y);
                        }
                        assert!(
                            layout.content_height
                                > layout.cards.last().unwrap().y
                                    + layout.cards.last().unwrap().height
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn narrow_layout_reserves_an_extra_row_and_expansion_reflows_following_cards() {
        let wide = Layout::new(780, 3, false, false);
        let narrow = Layout::new(540, 3, false, false);
        let expanded = Layout::new(540, 3, true, true);
        assert_eq!(narrow.preferences_y - wide.preferences_y, 64);
        assert_eq!(expanded.activity_y - narrow.activity_y, 254);
        assert_eq!(expanded.content_height - narrow.content_height, 756);
    }
}
