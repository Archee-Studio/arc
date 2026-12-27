use super::show;

#[test]
fn card_match_filters_material_and_std_overview() {
    let (mat, ok) = show("std/material.arcl", &[], &["C45".to_owned()]).expect("material C45");
    assert!(ok);
    assert!(mat.contains("C45"), "{mat}");

    #[cfg(all(debug_assertions, any(target_os = "linux", target_os = "macos")))]
    let started = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime);
    let (std_hit, ok_std) = show("std", &[], &["worm|gearbox".to_owned()]).expect("std pipe match");
    #[cfg(all(debug_assertions, any(target_os = "linux", target_os = "macos")))]
    {
        let elapsed = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime) - started;
        assert!(
            elapsed.tv_sec == 0,
            "std card CPU budget exceeded: {elapsed:?}"
        );
    }
    assert!(ok_std);
    assert!(
        std_hit.contains("worm") || std_hit.contains("gearbox"),
        "{std_hit}"
    );
}
