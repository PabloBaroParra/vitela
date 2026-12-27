//! Appearances generated for annotations that carry none.

use super::*;

#[test]
fn a_model_highlight_without_an_appearance_gets_one_generated() {
    let mut fixture = Fixture::with(|_| Vec::new());
    let mut log = std::mem::take(&mut fixture.document.pending_edits);
    log.apply(
        &mut fixture.document,
        Command::AddAnnotation(Annotation {
            id: AnnotationId(1),
            page: PageId(0),
            kind: AnnotationKind::Highlight {
                comment: None,
                opacity: pdf_document::annotation::Opacity::OPAQUE,
                rect: Rect {
                    x: 50.0,
                    y: 60.0,
                    width: 70.0,
                    height: 10.0,
                },
                color: Color {
                    r: 255,
                    g: 255,
                    b: 0,
                },
            },
        }),
    );
    fixture.document.pending_edits = log;
    let pending_before = fixture.document.pending_edits.clone();

    let (copy, report) = fixture.flatten();

    assert_eq!(
        report,
        FlattenReport {
            flattened: 1,
            generated: 1,
            ..FlattenReport::default()
        }
    );
    assert!(annot_subtypes(&copy).is_empty());
    let (_, xobjects) = content_and_xobjects(&copy);
    let form = form_content(&copy, &xobjects, b"VtFlat0");
    assert!(
        form.contains("1 1 0 rg"),
        "drawn in the highlight's colour: {form}"
    );
    assert!(
        form.contains("50 70 m 120 70 l 120 60 l 50 60 l h f"),
        "{form}"
    );
    assert_eq!(
        fixture.document.pending_edits, pending_before,
        "the session records nothing"
    );
}

#[test]
fn every_generated_subtype_draws_from_its_own_keys() {
    let cases: Vec<(&str, Dictionary, &str)> = vec![
        (
            "Underline",
            dictionary! { "C" => vec![0.into(), 0.into(), 1.into()] },
            " l S",
        ),
        ("StrikeOut", dictionary! {}, " l S"),
        ("Squiggly", dictionary! {}, " l S"),
        (
            "Square",
            dictionary! { "IC" => vec![Object::Real(0.5)], "BS" => dictionary! { "W" => 4 } },
            "re\nB",
        ),
        ("Circle", dictionary! {}, " c\n"),
        (
            "Line",
            dictionary! { "L" => vec![100.into(), 100.into(), 200.into(), 150.into()] },
            "100 100 m 200 150 l S",
        ),
        (
            "Ink",
            dictionary! { "InkList" => vec![Object::Array(vec![110.into(), 110.into(), 120.into(), 130.into()])] },
            "1 J 1 j",
        ),
        (
            "Polygon",
            dictionary! { "Vertices" => vec![100.into(), 100.into(), 150.into(), 150.into(), 200.into(), 100.into()] },
            " s\n",
        ),
        (
            "PolyLine",
            dictionary! { "Vertices" => vec![100.into(), 100.into(), 150.into(), 150.into()] },
            " S\n",
        ),
    ];
    let expected: Vec<&str> = cases.iter().map(|(_, _, op)| *op).collect();
    let fixture = Fixture::with(|doc| {
        cases
            .into_iter()
            .map(|(subtype, extra, _)| doc.add_object(annot(subtype, extra)))
            .collect()
    });

    let (copy, report) = fixture.flatten();

    assert_eq!(report.generated, expected.len());
    assert_eq!(report.flattened, expected.len());
    let (_, xobjects) = content_and_xobjects(&copy);
    for (index, op) in expected.iter().enumerate() {
        let form = form_content(&copy, &xobjects, format!("VtFlat{index}").as_bytes());
        assert!(form.contains(op), "form {index} lacks {op:?}: {form}");
    }
}

/// The quads come from the file: one far wider than any page, on a line one
/// unit high, must not grow the appearance with its width.
#[test]
fn a_squiggle_far_wider_than_a_page_stays_short() {
    let wide = [1.0e6_f32, 1.0e16];
    let fixture = Fixture::with(|doc| {
        wide.map(|right| {
            let [left, right] = [Object::Real(right / 1.0e3), Object::Real(right)];
            let quad = vec![
                left.clone(),
                1.into(),
                right.clone(),
                1.into(),
                left,
                0.into(),
                right,
                0.into(),
            ];
            doc.add_object(annot("Squiggly", dictionary! { "QuadPoints" => quad }))
        })
        .to_vec()
    });

    let (copy, report) = fixture.flatten();

    assert_eq!(report.generated, wide.len());
    let (_, xobjects) = content_and_xobjects(&copy);
    for index in 0..wide.len() {
        let form = form_content(&copy, &xobjects, format!("VtFlat{index}").as_bytes());
        let turns = form.matches(" l").count();
        assert!((2..=1_001).contains(&turns), "{turns} turns");
    }
}

/// What a file lists many times is drawn once: the copy of a small file must
/// not grow with how often its pages name the same annotation.
#[test]
fn an_annotation_listed_again_is_drawn_from_one_appearance() {
    let mut fixture = Fixture::with(|doc| {
        let line = doc.add_object(annot("Squiggly", dictionary! {}));
        vec![line, line, line]
    });
    let doc = fixture.base.as_lopdf_mut();
    let first = doc.get_pages()[&1];
    let twin = doc.get_dictionary(first).unwrap().clone();
    let parent = twin.get(b"Parent").unwrap().as_reference().unwrap();
    let twin = doc.add_object(twin);
    let tree = doc.get_dictionary_mut(parent).unwrap();
    tree.set("Kids", vec![first.into(), twin.into()]);
    tree.set("Count", 2);

    let report = super::super::stage::flatten_annotations(doc).unwrap();

    assert_eq!(report.flattened, 2, "once on each page");
    let forms = doc.objects.values().filter(|object| {
        let subtype = object.as_stream().map(|form| form.dict.get(b"Subtype"));
        matches!(subtype, Ok(Ok(Object::Name(name))) if name == b"Form")
    });
    assert_eq!(forms.count(), 1);
    for page in doc.get_pages().into_values() {
        let content = String::from_utf8(doc.get_page_content(page)).unwrap();
        assert_eq!(content.matches("/VtFlat0 Do").count(), 1, "{content}");
        assert!(!doc.get_dictionary(page).unwrap().has(b"Annots"));
    }
}
