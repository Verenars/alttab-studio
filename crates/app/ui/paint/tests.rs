use super::*;
use objc2_foundation::NSSize;

fn document(app: &str, detail: &str) -> Card {
    Card {
        app: app.into(),
        detail: detail.into(),
        state: State::Visible,
        icon: None,
        preview: None,
    }
}

#[test]
fn compact_captions_distinguish_documents() {
    let mut cards = [
        document("Editör", "A.txt"),
        document("Editör", "B.txt"),
        document("Finder", "Gizli"),
    ];
    assert_eq!(compact_caption(&cards, 0), "A.txt");
    assert_eq!(compact_caption(&cards, 1), "B.txt");
    assert_eq!(compact_detail(&cards, 1), "Editör");
    assert_eq!(compact_caption(&cards, 2), "Finder");
    assert_eq!(compact_detail(&cards, 2), "Gizli");
    cards[1].state = State::Hidden;
    assert_eq!(compact_caption(&cards, 1), "Editör");
}

#[test]
fn search_is_visible_even_when_the_result_list_is_empty() {
    for compact in [true, false] {
        let mut page = Page {
            grid: Grid::new(0, compact, NSSize::new(1280., 720.)),
            mode: "Pencereler",
            query: String::new(),
            cards: vec![],
            index: 0,
            highlighted: false,
            total: 0,
            holding: true,
            searching: true,
        };
        assert_eq!(query_text(&page.query), "Pencere ara…");
        assert_eq!(hint(&page), "0 sonuç");
        page.query = "çalışma".into();
        page.total = 4;
        page.index = 2;
        assert_eq!(hint(&page), "– / 4");
        assert_eq!(page.selected_slot(), None);
        page.highlighted = true;
        assert_eq!(query_text(&page.query), "çalışma");
        assert_eq!(hint(&page), "3 / 4");
    }
}

#[test]
fn single_page_highlight_can_move_without_a_header_redraw() {
    let mut page = Page {
        grid: Grid::new(2, false, NSSize::new(1280., 720.)),
        mode: "Pencereler",
        query: String::new(),
        cards: vec![document("Editör", "A.txt"), document("Finder", "Belgeler")],
        index: 0,
        highlighted: true,
        total: 2,
        holding: true,
        searching: false,
    };
    page.highlighted = false;
    assert_eq!(hint(&page), NEXT);
    page.highlighted = true;
    let first = hint(&page);
    assert_ne!(first, NEXT);
    page.index = 1;
    assert_eq!(hint(&page), first);
    page.total = page.grid.capacity + 1;
    assert_ne!(hint(&page), first);
}
