// Images in answers (roadmap Q6): a photo's credit rides in its Markdown
// title, `find` asks the API for a photo, and a Gallery is one item a line.

use houndui_core::catalog::Catalog;
use houndui_core::html::render;
use houndui_core::inline::{image_at, parse, plain, Span};
use houndui_core::parse::Parser;

fn html(text: &str) -> String {
    let mut p = Parser::new(Catalog::build(&[], &[]).unwrap());
    p.push(text);
    p.finish(false);
    render(&p)
}

#[test]
fn a_title_is_the_credit_with_its_links() {
    let md = r#"![Belém Tower](https://x.example/v1/media/images/t "[Jane \"JD\" Doe](https://commons.wikimedia.org/wiki/File:Torre_(Lisboa).jpg), [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/), via Wikimedia Commons") then text"#;
    let (src, alt, credit, end) = image_at(md, 0).unwrap();
    assert_eq!((src.as_str(), alt.as_str(), &md[end..]), ("https://x.example/v1/media/images/t", "Belém Tower", " then text"));
    let mut words = String::new();
    plain(&credit, &mut words);
    assert_eq!(words, "Jane \"JD\" Doe, CC BY-SA 4.0, via Wikimedia Commons");
    // The ")" inside the page's address is part of it.
    assert!(matches!(&credit[0], Span::Link(h, _) if h == "https://commons.wikimedia.org/wiki/File:Torre_(Lisboa).jpg"));
}

#[test]
fn links_keep_balanced_parentheses() {
    let s = parse("See [Mercury](https://en.wikipedia.org/wiki/Mercury_(planet)), the smallest.");
    assert!(matches!(&s[1], Span::Link(h, _) if h == "https://en.wikipedia.org/wiki/Mercury_(planet)"));
    assert!(matches!(&s[2], Span::Text(t) if t == ", the smallest."));
}

#[test]
fn a_credit_shows_under_its_photo_and_find_loads_nothing() {
    let h = html("![Tram 28](https://x.example/v1/media/images/t \"Ann, CC BY 2.0, via Flickr\")\n\n![Pastel de nata](find)\n");
    assert!(h.contains("<span class=\"pic\"><img src=\"https://x.example/v1/media/images/t\" srcset=\"https://x.example/v1/media/images/t?w=500 500w"), "{h}");
    assert!(h.contains("<small class=\"credit\">Ann, CC BY <span class=\"nb\">2.0,</span> via Flickr</small>"), "{h}");
    assert!(h.contains("referrerpolicy=\"no-referrer\""));
    assert!(h.contains("<span class=\"img-missing\" role=\"img\" aria-label=\"Pastel de nata\">Pastel de nata</span>"), "{h}");
    assert!(!h.contains("src=\"find\""));
}

#[test]
fn a_gallery_is_one_item_a_line_with_its_caption() {
    let h = html("<Gallery>\n![Sword](https://a.example/s.png) **Sword** – 1,240 units\n![Shield](find)\nTotals are for May.\n</Gallery>\n");
    assert!(h.contains("<div class=\"gallery\"><figure><img src=\"https://a.example/s.png\" alt=\"Sword\""), "{h}");
    assert!(h.contains("<figcaption><span><strong>Sword</strong>1,240 units</span></figcaption></figure>"), "{h}");
    assert!(h.contains("<figure><span class=\"img-missing\""), "{h}");
    // Words on a line without an image follow the grid.
    assert!(h.contains("</div><p>Totals are for May.</p>"), "{h}");
}
