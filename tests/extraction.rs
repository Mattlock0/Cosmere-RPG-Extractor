use cosmere_rpg_extractor::modules::{Line, config::settings, layout::*};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
fn run(args: &[&str], cwd: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_cosmere-rpg-extractor"))
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap()
}
fn fixture(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("fixture-{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    // Deliberately write the right column first. The image is a raw 120 x 120 red square.
    let content = "BT /F 23 Tf 100 720 Td (The Crossing) Tj ET\nBT /F 18 Tf 320 610 Td (Arrive) Tj /F 10 Tf 0 -25 Td (See map 1 and map 1.) Tj ET\nBT /F 18 Tf 55 610 Td (Running This Chapter) Tj /F 10 Tf 0 -25 Td (Guidance.) Tj ET\nBT /F 12 Tf 320 500 Td (Map 1: Camp) Tj ET\nq 120 0 0 120 320 350 cm /Im Do Q";
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut objects=vec!["<< /Type /Catalog /Pages 2 0 R >>".to_string(),"<< /Type /Pages /Count 1 /Kids [3 0 R] >>".into(),"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F 4 0 R >> /XObject << /Im 6 0 R >> >> /Contents 5 0 R >>".into(),"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),format!("<< /Length {} >>\nstream\n{content}\nendstream",content.len())].into_iter().map(String::into_bytes).collect::<Vec<_>>();
    let mut img=b"<< /Type /XObject /Subtype /Image /Width 120 /Height 120 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length 43200 >>\nstream\n".to_vec();
    img.extend([255, 0, 0].repeat(14400));
    img.extend(b"\nendstream");
    objects.push(img);
    let mut xref = "xref\n0 7\n0000000000 65535 f \n".to_string();
    for (i, obj) in objects.iter().enumerate() {
        xref += &format!("{:010} 00000 n \n", pdf.len());
        pdf.extend(format!("{} 0 obj\n", i + 1).bytes());
        pdf.extend(obj);
        pdf.extend(b"\nendobj\n");
    }
    pdf.extend(
        format!(
            "{xref}trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            pdf.len()
        )
        .bytes(),
    );
    fs::write(dir.join("Demo.pdf"), pdf).unwrap();
    dir
}
fn verify_page_batches(dir: &Path) {
    use cosmere_rpg_extractor::shared::pdf::{lines, lines_and_text, ordered_pages, page_text};
    let pdf = hayro_syntax::Pdf::new(std::sync::Arc::new(fs::read(dir.join("Demo.pdf")).unwrap()))
        .unwrap();
    let text = page_text(&pdf, 1).unwrap();
    let positioned = lines(&pdf, 1).unwrap();
    let requests: Vec<_> = (1..20).rev().chain([1, 1]).collect();
    let decoded = ordered_pages(&pdf, "fixture", requests.clone(), |reader, page| {
        (page, lines_and_text(reader, 1).unwrap())
    });
    let mut order = Vec::new();
    for (actual, (requested, (rows, plain))) in decoded {
        order.push(actual);
        assert_eq!(actual, requested);
        assert_eq!(plain, text);
        assert_eq!(rows, positioned);
    }
    assert_eq!(order, requests);
}

#[test]
fn synthetic_pipeline() {
    let dir = fixture("pipeline");
    verify_page_batches(&dir);
    fs::create_dir_all(dir.join("copyrighted")).unwrap();
    fs::copy(dir.join("Demo.pdf"), dir.join("copyrighted/Demo.pdf")).unwrap();
    fs::write(
        dir.join("manual.yaml"),
        "title: Test Manual\nsetting: North\nstart: 1\nend: 1\nchapters: {1: Navigation}\n",
    )
    .unwrap();
    fs::write(dir.join("sources.yaml"), "vault_root: output\npdf_dir: copyrighted\nreport_dir: diagnostics\nhandbooks:\n  - pdf: copyrighted/Demo.pdf\n    profile: manual.yaml\n    out_dir: output/Handbooks\nmodules:\n  - pdf: copyrighted/Demo.pdf\n    profile: cosmere\n    out_dir: output/modules\n    statblocks_dir: output/adversaries\nstatblocks:\n  - pdf: copyrighted/Demo.pdf\n    profile: custom\n    pages: '1'\n    out_dir: output/statblocks\n").unwrap();
    let manual = run(
        &[
            "handbook",
            "--pdf",
            "copyrighted/Demo.pdf",
            "--profile",
            "manual.yaml",
            "--chapter",
            "0",
            "--strict",
        ],
        &dir,
    );
    assert!(manual.status.success(), "{manual:?}");
    let chapter =
        fs::read_to_string(dir.join("output/Handbooks/Test Manual/Chapters/Navigation.md"))
            .unwrap();
    assert!(!chapter.contains("\ntitle:") && !chapter.contains("\n# Navigation"));
    assert!(!chapter.contains("[[copyrighted/Demo.pdf#page="));
    assert!(!chapter.contains("\nid:") && !chapter.contains("rule-id:"));
    assert!(!dir.join("output/Handbooks/.cosmere-registry").exists());
    let rules = cosmere_rpg_extractor::handbook::Lookup::scan(&dir.join("output/Handbooks"))
        .unwrap()
        .resolve("North", &mut vec![]);
    assert_eq!(
        rules["arrive"],
        "Handbooks/Test Manual/Chapters/Navigation#Arrive"
    );
    assert_eq!(
        rules["navigation"],
        "Handbooks/Test Manual/Chapters/Navigation"
    );
    for (book, world) in [("Test Manual", "North"), ("Another Manual", "South")] {
        fs::write(
            dir.join("manual.yaml"),
            format!(
                "title: {book}\nsetting: {world}\nstart: 1\nend: 1\nchapters: {{1: Navigation}}\n"
            ),
        )
        .unwrap();
        let result = run(
            &[
                "handbook",
                "--registry",
                "--pdf",
                "copyrighted/Demo.pdf",
                "--profile",
                "manual.yaml",
                "--strict",
            ],
            &dir,
        );
        assert!(result.status.success(), "{result:?}");
        let file = dir.join(format!("output/Handbooks/.cosmere-registry/{book}.yaml"));
        let records = fs::read_to_string(file).unwrap();
        assert!(records.contains(".section.arrive") && !records.contains("## Arrive"));
    }
    let index =
        cosmere_rpg_extractor::handbook::Lookup::load(&dir.join("output/Handbooks")).unwrap();
    assert_eq!(index.candidates("North").0["arrive"], rules["arrive"]);
    assert!(index.candidates("South").0["arrive"].contains("Another Manual/"));
    let args = [
        "module",
        "--pdf",
        "Demo.pdf",
        "--report-dir",
        "diagnostics",
        "--strict",
    ];
    let r = run(&args, &dir);
    assert!(r.status.success(), "{r:?}");
    let path = dir.join("output/modules/Demo/01 - The Crossing/01 - Arrive.md");
    let text = fs::read_to_string(&path).unwrap();
    let overview = fs::read_to_string(dir.join("output/modules/Demo/Demo.md")).unwrap();
    assert!(!text.contains("\ntitle:") && !overview.contains("\ntitle:"));
    assert!(overview.contains("Demo/Assets/Maps/Maps"));
    for kind in ["Illustrations", "Handouts"] {
        assert!(!overview.contains(&format!("Assets/{kind}")));
        assert!(!dir.join("output/modules/Demo/Assets").join(kind).exists());
    }
    assert_eq!(
        text.matches("![[modules/Demo/Assets/Maps/Map 1 - Camp.png]]")
            .count(),
        1
    );
    assert_eq!(text.matches("|map 1]]").count(), 2);
    assert!(!text.contains("Guidance."));
    assert!(
        fs::read_to_string(path.parent().unwrap().join("01 - The Crossing.md"))
            .unwrap()
            .contains("Guidance.")
    );
    let image = fs::read(dir.join("output/modules/Demo/Assets/Maps/Map 1 - Camp.png")).unwrap();
    let mut decoder = png::Decoder::new(std::io::Cursor::new(image))
        .read_info()
        .unwrap();
    let mut data = vec![0; 43200];
    let info = decoder.next_frame(&mut data).unwrap();
    assert_eq!((info.width, info.height), (120, 120));
    assert_eq!(data, [255, 0, 0].repeat(14400));
    fs::write(&path, "edit").unwrap();
    fs::write(dir.join("output/modules/Demo/old.md"), "old").unwrap();
    assert!(run(&args, &dir).status.success());
    assert_eq!(fs::read_to_string(path).unwrap(), text);
    assert!(dir.join("output/modules/Demo/old.md").exists());
    assert!(dir.join("diagnostics/Demo.md").exists());
    assert!(
        run(
            &[
                "statblocks",
                "--pdf",
                "Demo.pdf",
                "--pages",
                "1",
                "--format",
                "raw"
            ],
            &dir
        )
        .status
        .success()
    );
    assert!(
        fs::read_to_string(dir.join("output/statblocks/1.txt"))
            .unwrap()
            .contains("Guidance.")
    );
}
// Small synthetic sourcebooks use the real presets' page ranges.
fn adversary_pdf(path: &Path, pages: u32, stat_page: u32, focus: u32, unique: &str) {
    let stats = format!(
        "BT /F 10 Tf 55 720 Td (Scout) Tj 0 -14 Td (Tier 1 Rival - Medium Humanoid) Tj 0 -14 Td (Physical Cognitive Spiritual) Tj 0 -14 Td (str def spd int def wil awa def pre) Tj 0 -14 Td (1 14 3 0 11 1 3 16 3) Tj 0 -14 Td (Health: 18 \\(14-22\\) Focus: {focus} Investiture: 0) Tj 0 -14 Td (Movement: 30 ft.) Tj 0 -14 Td (Senses: 20 ft. \\(sight\\)) Tj ET"
    );
    let unique_stats = stats.replace("(Scout)", &format!("({unique})"));
    let kids = (7..7 + pages)
        .map(|n| format!("{n} 0 R"))
        .collect::<Vec<_>>()
        .join(" ");
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Count {pages} /Kids [{kids}] >>"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        "<< /Length 0 >>\nstream\n\nendstream".to_owned(),
        format!("<< /Length {} >>\nstream\n{stats}\nendstream", stats.len()),
        format!(
            "<< /Length {} >>\nstream\n{unique_stats}\nendstream",
            unique_stats.len()
        ),
    ];
    for page in 1..=pages {
        let content = match page {
            p if p == stat_page => 5,
            p if p == stat_page + 1 => 6,
            _ => 4,
        };
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F 3 0 R >> >> /Contents {content} 0 R >>"));
    }
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut xref = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for (i, object) in objects.iter().enumerate() {
        xref += &format!("{:010} 00000 n \n", pdf.len());
        pdf.extend(format!("{} 0 obj\n{object}\nendobj\n", i + 1).bytes());
    }
    let offset = pdf.len();
    pdf.extend(
        format!(
            "{xref}trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{offset}\n%%EOF\n",
            objects.len() + 1
        )
        .bytes(),
    );
    fs::write(path, pdf).unwrap();
}

#[test]
fn combined_adversaries_prefer_world_guide() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("combined-fixture-{}", std::process::id()));
    let sources = dir.join("copyrighted");
    fs::create_dir_all(&sources).unwrap();
    adversary_pdf(
        &sources.join("Advanced Adversaries.pdf"),
        21,
        5,
        1,
        "Soldier",
    );
    adversary_pdf(&sources.join("Stonewalkers.pdf"), 173, 136, 2, "Guard");
    adversary_pdf(
        &sources.join("Stormlight World Guide.pdf"),
        269,
        191,
        5,
        "Hunter",
    );
    fs::write(sources.join("Extra Stonewalkers.pdf"), "Unconfigured PDF").unwrap();
    let result = run(&["extract", "--all"], &dir);
    assert!(result.status.success(), "{result:?}");
    let shared = dir.join("output/Stormlight/Adversaries");
    let scout = fs::read_to_string(shared.join("Scout.md")).unwrap();
    assert!(scout.contains("focus: 5"), "{scout}");
    assert!(shared.join("Guard.md").is_file());
    assert!(shared.join("Hunter.md").is_file());
    assert!(shared.join("Soldier.md").is_file());
    assert_eq!(fs::read_dir(&shared).unwrap().count(), 4);
    assert!(
        !dir.join("output/Stormlight/Modules/Stonewalkers/Adversaries/Scout.md")
            .exists()
    );
    assert!(
        dir.join("output/Stormlight/Modules/Stonewalkers/Stonewalkers.md")
            .is_file()
    );
}

#[test]
fn combined_uses_explicit_source_config() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("configured-fixture-{}", std::process::id()));
    fs::create_dir_all(dir.join("copyrighted")).unwrap();
    adversary_pdf(&dir.join("copyrighted/Custom.pdf"), 2, 1, 7, "Sentinel");
    fs::write(dir.join("sources.yaml"), "vault_root: output\npdf_dir: copyrighted\nstatblocks:\n  - pdf: copyrighted/Custom.pdf\n    profile: custom\n    pages: 1-2\n    out_dir: output/Custom/Adversaries\n").unwrap();
    let result = run(&["extract", "--all", "--strict"], &dir);
    assert!(result.status.success(), "{result:?}");
    let scout = fs::read_to_string(dir.join("output/Custom/Adversaries/Scout.md")).unwrap();
    assert!(scout.contains("focus: 7"), "{scout}");
    assert!(dir.join("output/Custom/Adversaries/Sentinel.md").is_file());
    fs::remove_file(dir.join("output/Custom/Adversaries/Scout.md")).unwrap();
    assert!(
        run(&["statblocks", "--pdf", "copyrighted/Custom.pdf"], &dir)
            .status
            .success()
    );
    assert!(dir.join("output/Custom/Adversaries/Scout.md").is_file());
    assert!(!dir.join("output/statblocks").exists());
}

#[test]
fn configured_book_outputs_share_a_vault_root() {
    let dir = fixture("nested-outputs");
    fs::create_dir_all(dir.join("copyrighted")).unwrap();
    fs::copy(dir.join("Demo.pdf"), dir.join("copyrighted/Demo.pdf")).unwrap();
    fs::write(
        dir.join("manual.yaml"),
        "title: Test Manual\nsetting: North\nstart: 1\nend: 1\nchapters: {1: Navigation}\nsheets: [1]\n",
    )
    .unwrap();
    fs::write(dir.join("sources.yaml"), "vault_root: vault\npdf_dir: Sources/PDFs\nreport_dir: diagnostics\nhandbooks:\n  - pdf: copyrighted/Demo.pdf\n    profile: manual.yaml\n    out_dir: vault/North/Handbooks\nmodules:\n  - pdf: copyrighted/Demo.pdf\n    profile: cosmere\n    out_dir: vault/North/Modules\n    statblocks_dir: vault/North/Adversaries\n").unwrap();
    let result = run(&["extract", "--all", "--registry", "--strict"], &dir);
    assert!(result.status.success(), "{result:?}");
    let vault = dir.join("vault");
    let handbooks = vault.join("North/Handbooks");
    let modules = vault.join("North/Modules");
    let manual = fs::read_to_string(handbooks.join("Test Manual/Test Manual.md")).unwrap();
    assert!(manual.contains("[[North/Handbooks/Test Manual/Chapters/Navigation"));
    let scene = modules.join("Demo/01 - The Crossing/01 - Arrive.md");
    let text = fs::read_to_string(&scene).unwrap();
    assert!(text.contains("![[North/Modules/Demo/Assets/Maps/Map 1 - Camp.png]]"));
    assert!(manual.contains("![[Sources/PDFs/Demo.pdf#page=1]]"));
    assert!(vault.join("Sources/PDFs/Demo.pdf").is_file());
    assert!(!vault.join("copyrighted").exists());
    assert!(!vault.join("North/copyrighted").exists());
    assert!(dir.join("diagnostics/Test Manual.md").is_file());
    assert!(dir.join("diagnostics/Demo.md").is_file());
    assert!(!dir.join("output").exists());
    assert!(
        run(
            &["validate", "--out-dir", "vault/North/Handbooks", "--strict"],
            &dir
        )
        .status
        .success()
    );
    let scanned = cosmere_rpg_extractor::handbook::Lookup::scan_in(&handbooks, &vault).unwrap();
    let cached = cosmere_rpg_extractor::handbook::Lookup::load_in(&handbooks, &vault).unwrap();
    assert_eq!(scanned.candidates("North").0, cached.candidates("North").0);
    assert_eq!(
        cached.candidates("North").0["arrive"],
        "North/Handbooks/Test Manual/Chapters/Navigation#Arrive"
    );
    for args in [
        vec!["module", "--pdf", "copyrighted/Demo.pdf", "--strict"],
        vec![
            "module",
            "--registry",
            "--pdf",
            "copyrighted/Demo.pdf",
            "--strict",
        ],
    ] {
        let result = run(&args, &dir);
        assert!(result.status.success(), "{result:?}");
        assert_eq!(fs::read_to_string(&scene).unwrap(), text);
    }
}

#[test]
fn unconfigured_sources_require_explicit_destinations() {
    let dir = fixture("unconfigured");
    fs::write(
        dir.join("sources.yaml"),
        "vault_root: vault\npdf_dir: PDFs\n",
    )
    .unwrap();
    for args in [
        vec!["handbook", "--pdf", "Demo.pdf"],
        vec!["module", "--pdf", "Demo.pdf"],
        vec!["statblocks", "--pdf", "Demo.pdf", "--pages", "1"],
    ] {
        let result = run(&args, &dir);
        assert!(!result.status.success(), "{result:?}");
        assert!(String::from_utf8_lossy(&result.stderr).contains("--out-dir"));
    }
    assert!(!dir.join("output").exists());
    assert!(!dir.join("vault").exists());
}

#[test]
fn overrides() {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/override.yaml");
    fs::write(&file, "columns: 1\nsymbols:\n  U+E001: Special\n").unwrap();
    let s = settings("stonewalkers", Some(&file)).unwrap();
    assert_eq!(s.columns, 1);
    assert_eq!(s.offset, 4);
    let mut l = vec![Line {
        x: 50.,
        y: 100.,
        size: 10.,
        text: "\u{e001} #OPPORTUNITY# \u{e002}".into(),
        ..Default::default()
    }];
    let mut warnings = vec![];
    order(&mut l, 22, &s, 612., 792., &mut warnings);
    assert_eq!(l[0].text, "Special [Opportunity] [Unknown Symbol U+E002]");
    assert_eq!(warnings.len(), 1);
}
#[test]
fn local_books() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    if std::env::var_os("COSMERE_TEST_BOOKS").is_none() {
        return;
    }
    for book in ["Stonewalkers", "Stormlight Scenarios"] {
        let pdf = format!("copyrighted/{book}.pdf");
        if !root.join(&pdf).is_file() {
            continue;
        }
        let r = run(
            &[
                "module",
                "--pdf",
                &pdf,
                "--out-dir",
                "target/test-books",
                "--statblocks-dir",
                "target/test-books/statblocks",
                "--report-dir",
                "target/test-reports",
            ],
            root,
        );
        assert!(r.status.success(), "{r:?}");
        if book == "Stonewalkers" {
            let module = root.join("target/test-books/Stonewalkers");
            let intro = |name: &str| {
                fs::read_to_string(module.join("00 - Introduction").join(name)).unwrap()
            };
            assert!(
                intro("00 - Introduction.md")
                    .contains("*[[Stonewalkers/Stonewalkers|Stonewalkers]]*")
            );
            if root.join("copyrighted/Stormlight Handbook.pdf").exists() {
                assert!(
                    intro("01 - About This Book.md")
                        .contains("*[[copyrighted/Stormlight Handbook.pdf|Stormlight Handbook]]*")
                );
            }
            let welcome = intro("02 - Welcome to Roshar.md");
            assert!(intro("00 - Introduction.md").contains(
                "## Welcome to Roshar\n![[Stonewalkers/00 - Introduction/02 - Welcome to Roshar]]"
            ));
            assert!(!welcome.contains("\n# Welcome to Roshar\n"));
            let pronunciation = intro("07 - Pronunciation Guide.md");
            assert!(pronunciation.contains("of NPC names.)\n\nAs with all worlds"));
            assert!(!intro("06 - Minor Characters.md").contains("As with all worlds"));
            assert_eq!(pronunciation.matches("\n| ").count(), 40);
            assert!(pronunciation.contains("TAL-uh-nel ee-LIN"));
            assert!(intro("06 - Minor Characters.md").contains(" | RIT DAH-tuhr KLOO-tee-oh |"));
            assert!(module.join("Characters/Rit-daughter-Clutio.md").is_file());
            let scene = |name: &str| fs::read_to_string(module.join(name)).unwrap();
            let search = scene("02 - Weeper’s Trail/02 - Searching the Warcamps.md");
            assert!(search.contains("| Scene | Scene Summary | Active Hook | Passive Hook |"));
            assert!(search.contains("#Chasm Offensive\\|Chasm Offensive]]"));
            assert_eq!(search.matches("Roleplaying Ryvlk\n").count(), 1);
            let storm = scene("04 - Into the Valley/02 - The Everstorm.md");
            assert!(storm.contains("| Damage | Ship State | Failures |"));
            assert!(storm.contains("> [!quote] Read Aloud\n> From a distance"));
            let battle = scene("05 - The Eighty’s War/01 - Call to Arms.md");
            assert!(!battle.contains("Murder Holes"));
            assert!(battle.contains("colored hair wraps."));
            assert!(
                scene("07 - What Was and What Could Be/05 - The Herald Herself.md")
                    .contains("## To Relight the Flame of Knowledge")
            );
            let appendix = scene("Adversaries/Adversaries.md");
            assert!(appendix.contains("> [!note] Archer Tactics"));
            assert!(!appendix.contains("[!quote] Read Aloud"));
            assert!(!appendix.contains("▶ Distracting Illusion"));
            assert!(!appendix.contains("\n[Complication]\n"));
            assert!(
                appendix.find("## Juvenile Whitespine").unwrap()
                    < appendix.find("Whitespine Tactics").unwrap()
            );
            assert_eq!(welcome.matches("\n| ").count(), 12);
            assert!(welcome.contains("| Jezrien | Windrunners | 1 | Adhesion, Gravitation |"));
            assert!(!welcome.contains("Jezrien, Nale"));
            assert!(welcome.contains("The Heralds are mythical religious figures"));
            assert!(welcome.contains("\n\n**Bonding Spren and Radiant Powers.**"));
            let running = intro("03 - Running the Adventure.md");
            assert!(running.contains("> [!quote] Read Aloud\n> Text in a box"));
            assert!(running.contains("in **bold**,"));
            assert!(running.contains("in ***bold italics***,"));
            let summary = intro("04 - Adventure Summary.md");
            assert!(summary.contains("```mermaid\nflowchart TD"));
            assert!(summary.contains("<i>For 1st-Level Characters</i>"));
            assert!(
                intro("05 - Notable Characters.md")
                    .contains("![[Stonewalkers/Characters/Ylt the Truthwatcher]]")
            );
            assert_eq!(
                intro("08 - Character Connections.md")
                    .matches("\n| ")
                    .count(),
                8
            );
            let valley = fs::read_to_string(
                module.join("04 - Into the Valley/04 - The Valley of the Nightwatcher.md"),
            )
            .unwrap();
            assert!(valley.contains(&format!(
                "- Event: Kaiana Aids Ylt{}",
                "\n  - [ ] Complication".repeat(3)
            )));
            assert!(!valley.contains("Triggers when the final"));
            assert!(root.join("target/test-books/statblocks/Ylt.md").is_file());
            let ylt =
                fs::read_to_string(module.join("Characters/Ylt the Truthwatcher.md")).unwrap();
            assert!(ylt.contains("aliases: [\"Ylt\"]"));
            assert!(!ylt.contains("\n# Ylt the Truthwatcher\n"));
            assert!(ylt.contains("![[Stonewalkers/Assets/Illustrations/Ylt.png]]"));
            let portrait = fs::read(module.join("Assets/Illustrations/Axies.png")).unwrap();
            let mut decoder = png::Decoder::new(std::io::Cursor::new(portrait))
                .read_info()
                .unwrap();
            let mut pixels = vec![0; 270 * 307 * 4];
            let frame = decoder.next_frame(&mut pixels).unwrap();
            assert_eq!(frame.color_type, png::ColorType::Rgba);
            assert!(pixels[(16 * 270 + 232) * 4 + 3] < 10);
            assert!(pixels[(120 * 270 + 130) * 4 + 3] > 240);
            let item = fs::read_to_string(module.join("Items/Raysium Knife.md")).unwrap();
            assert!(item.contains("---\n```statblock\nlayout: Cosmere RPG Item\n"));
            assert!(item.contains("damage_die: 1d4\ndamage_type: keen\nrange: Melee"));
            assert!(item.contains("expert_traits:\n- Offhand\n- Thrown [20/60]"));
            assert!(!item.contains("aliases:"));
            assert!(item.contains("description: This knife"));
            assert_eq!(item.matches("\n- name: ").count(), 2);
            assert!(item.contains("corresponding anti-Light."));
            assert!(item.trim_end().ends_with("```"));
            let blade = fs::read_to_string(module.join("Items/Taln’s Honorblade.md")).unwrap();
            assert_eq!(blade.matches("\n- name: ").count(), 3);
            assert!(blade.contains("unique_traits_note: If you lose your bond"));
            let shackles = fs::read_to_string(module.join("Items/Aluminum Shackles.md")).unwrap();
            assert!(shackles.contains("description:"));
            assert!(!shackles.contains("unique_traits"));
            let report =
                fs::read_to_string(root.join("target/test-reports/Stonewalkers.md")).unwrap();
            assert_eq!(report.matches("- chapter ").count(), 7);
            assert_eq!(report.matches("- scene ").count(), 37);
            let note=fs::read_to_string(root.join("target/test-books/Stonewalkers/01 - Honor Beyond the Storm/01 - Shelter From the Storm.md")).unwrap();
            assert!(note.contains("> [!quote]"));
            assert_eq!(
                note.matches("![[Stonewalkers/Assets/Maps/Map 1.2").count(),
                1
            );
            let img = fs::read(
                root.join("target/test-books/Stonewalkers/Assets/Maps/Map 1.2 - The Caravan.png"),
            )
            .unwrap();
            assert_eq!(img[16..24], [0, 0, 7, 128, 0, 0, 9, 178]);
        } else {
            let collection = root.join("target/test-books/Stormlight Scenarios");
            let intro = fs::read_to_string(collection.join("Stormlight Scenarios.md")).unwrap();
            assert!(intro.contains("\ntype: introduction\n"));
            assert!(!intro.contains("\nmodule: "));
            assert!(
                intro.contains(
                    "[[Stormlight Scenarios/The Cost of Redemption/The Cost of Redemption|"
                )
            );
            let adventure = collection.join("The Cost of Redemption");
            let note = fs::read_to_string(adventure.join("The Cost of Redemption.md")).unwrap();
            assert!(note.contains("[[Stormlight Scenarios/Stormlight Scenarios|"));
            assert!(!note.contains("## Galleries"));
            assert!(!adventure.join("Assets").exists());
        }
    }
}
