use arc_paper::zoom::{
    ZoomBox, ZoomRegion, ZoomRequest, crop_svg_to_zoom, resolve_zoom_box, resolve_zoom_region,
};

fn zreq(query: &str, margin_ratio: f64, min_margin_mm: f64, output_width_px: u32) -> ZoomRequest {
    ZoomRequest {
        query: query.to_owned(),
        margin_ratio,
        min_margin_mm,
        output_width_px,
    }
}

#[test]
fn zoom_resolve_and_vector_svg_crop_roundtrip() {
    let region = |name: &str, tags: &[&str], bbox_mm| ZoomRegion {
        name: name.to_owned(),
        tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
        bbox_mm,
    };
    let regions = [
        region("section_aa", &["view"], (250.0, 0.0, 390.0, 160.0)),
        region("detail_b", &["view"], (410.0, 20.0, 470.0, 70.0)),
        region("worm bearings", &["bearing"], (40.0, 60.0, 120.0, 90.0)),
        region("oil_gauge", &["oil", "level"], (170.0, 18.0, 192.0, 66.0)),
    ];

    let oil_res = resolve_zoom_region(&regions, &zreq("oil level", 0.15, 5.0, 1200));
    assert!(oil_res.is_ok());

    let worm_res = resolve_zoom_region(&regions, &zreq("worm bearings", 0.1, 4.0, 800));
    assert!(worm_res.is_ok());
    if let Ok(worm_zoom) = worm_res {
        assert!(worm_zoom.matched_names.iter().any(|n| n == "worm bearings"));
        assert!(worm_zoom.viewbox.2 > 60.0);
    }

    let sec_res = resolve_zoom_region(&regions, &zreq("section_aa", 0.0, 2.0, 1000));
    assert!(sec_res.is_ok());
    if let Ok(sec_zoom) = sec_res {
        assert_eq!(sec_zoom.matched_names, vec!["section_aa".to_owned()]);
        assert!((sec_zoom.viewbox.0 - 248.0).abs() < 1e-9);
        assert!((sec_zoom.viewbox.2 - 144.0).abs() < 1e-9);
    }

    let detail_res = resolve_zoom_region(&regions, &zreq("detail_b", 0.0, 0.0, 600));
    assert!(detail_res.is_ok());
    if let Ok(detail_zoom) = detail_res {
        assert_eq!(detail_zoom.matched_names, vec!["detail_b".to_owned()]);
        assert_eq!(detail_zoom.height_px, 500);
    }

    let explicit_res = resolve_zoom_box(
        "manual",
        ZoomBox {
            min_x: 10.0,
            min_y: 20.0,
            max_x: 110.0,
            max_y: 70.0,
        },
        0.0,
        0.0,
        1000,
    );
    assert!(explicit_res.is_ok());

    if let (Ok(oil_zoom), Ok(explicit)) = (oil_res, explicit_res) {
        assert_eq!(oil_zoom.width_px, 1200);
        let expected_ratio = oil_zoom.viewbox.3 / oil_zoom.viewbox.2;
        let actual_ratio = f64::from(oil_zoom.height_px) / f64::from(oil_zoom.width_px);
        assert!((actual_ratio - expected_ratio).abs() < 0.005);
        assert!(oil_zoom.viewbox.2 > 22.0 + 10.0 - 1e-6);
        assert_eq!(explicit.height_px, 500);

        let source_svg = "<?xml version=\"1.0\"?>\n<!-- sheet -->\n<svg xmlns=\"http://www.w3.org/2000/svg\" id=\"sheet\" width=\"420mm\" height=\"297mm\" viewBox=\"0 0 420 297\" style=\"background:#fff\">\n<defs><style>.t{stroke:#111}</style></defs>\n<line class=\"t\" x1=\"20\" y1=\"90\" x2=\"80\" y2=\"118\"/>\n<path d=\"M 175 20 L 188 62\"/>\n<circle cx=\"180\" cy=\"40\" r=\"3\"/>\n<text x=\"182\" y=\"35\">OIL</text>\n</svg>\n";
        let cropped_res = crop_svg_to_zoom(source_svg, &oil_zoom);
        assert!(cropped_res.is_ok());
        if let Ok(cropped) = cropped_res {
            let expect_vb = format!(
                "viewBox=\"{:.4} {:.4} {:.4} {:.4}\"",
                oil_zoom.viewbox.0, oil_zoom.viewbox.1, oil_zoom.viewbox.2, oil_zoom.viewbox.3
            );
            for needle in [
                "<?xml version=\"1.0\"?>\n<!-- sheet -->\n",
                "xmlns=\"http://www.w3.org/2000/svg\"",
                "id=\"sheet\"",
                "style=\"background:#fff\"",
                "<defs><style>.t{stroke:#111}</style></defs>",
                "<line class=\"t\" x1=\"20\" y1=\"90\" x2=\"80\" y2=\"118\"/>",
                "<path d=\"M 175 20 L 188 62\"/>",
                "<circle cx=\"180\" cy=\"40\" r=\"3\"/>",
                "<text x=\"182\" y=\"35\">OIL</text>",
                expect_vb.as_str(),
            ] {
                assert!(cropped.contains(needle));
            }
            assert!(cropped.contains(&format!("width=\"{}\"", oil_zoom.width_px)));
            assert!(cropped.contains(&format!("height=\"{}\"", oil_zoom.height_px)));
            assert!(!cropped.contains("viewBox=\"0 0 420 297\""));
        }

        let sc_res = crop_svg_to_zoom(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 10'/>",
            &explicit,
        );
        assert!(sc_res.is_ok());
        if let Ok(sc) = sc_res {
            assert!(sc.ends_with("/>"));
            assert!(sc.contains("viewBox=\"10.0000 20.0000 100.0000 50.0000\""));
        }

        let bad_svg = crop_svg_to_zoom("<html><body>not svg</body></html>", &explicit);
        assert!(bad_svg.is_err());
    }

    assert!(
        resolve_zoom_region(&regions, &zreq("nonexistent turbo manifold", 0.1, 2.0, 800)).is_err()
    );
    assert!(resolve_zoom_region(&regions, &zreq("detail_b", 0.0, 0.0, 0)).is_err());
}
