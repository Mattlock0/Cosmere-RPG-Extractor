//! Reviewed first-edition changes. Keep source-specific edits upstream of links,
// graph construction and serialization. Raw page exports retain the source text.
use crate::{
    Beast,
    errata_site::{URL, VERSION},
    modules::layout::Note,
    structure::{Role, Skill},
};

pub fn reference() -> String {
    format!("[Official Cosmere RPG errata · {VERSION}]({URL})")
}

fn patch(text: &mut String, changes: &[(&str, &str)]) {
    for &(old, new) in changes {
        if text.contains(old) {
            *text = text.replace(old, new);
        }
    }
}

pub(crate) fn handbook(
    title: &str,
    body: &mut String,
    requirement: &mut String,
    activation: &mut String,
) {
    patch(
        body,
        &[
            (
                "die shows a 17, 18, 19, or 20",
                "die shows a 16, 17, 18, 19, or 20",
            ),
            (
                "merchant’s cognitive defense",
                "merchant’s Spiritual defense",
            ),
            (
                "Stunned condition temporarily halves",
                "Slowed condition temporarily halves",
            ),
            ("Watchers of Pailiah", "the Eyes of Pala"),
            (
                "giving it the Heavy trait",
                "giving it the Cumbersome trait",
            ),
            (
                "Acrobatics and Athletics tests",
                "Agility and Athletics tests",
            ),
            (
                "the item’s user can’t benefit from the expert traits of those items in combat",
                "you can’t personally benefit from its expert traits in combat",
            ),
            (
                "At tier 2, a character might even",
                "At tier 3, a character might even",
            ),
            (
                "choose either an unarmed attack or a weapon",
                "choose a weapon",
            ),
            ("Reactive Attack reaction", "Reactive Strike reaction"),
            ("Jorni’s Spiritual defense", "Jorni’s Cognitive defense"),
            (
                "along with the +3 from the plot die",
                "along with the +2 from the plot die",
            ),
            (
                "along with the+2 from the plot die",
                "along with the +2 from the plot die",
            ),
            (
                "divide the threat value by half for each tier above them",
                "halve the threat value for each tier the PCs are above them",
            ),
        ],
    );
    if body.contains("| PC Tier | Role and Number |") {
        *body = body
            .split_inclusive('\n')
            .map(|row| {
                if row.starts_with('|') && row.contains("Minions or") {
                    row.replace("Standard", "Rival")
                } else {
                    row.to_owned()
                }
            })
            .collect();
    }
    match title.split(" (").next().unwrap() {
        "Unleashed Entropy" => {
            let changes = [(
                "Spark Sending talent or Gout of Flame talent",
                "Gout of Flame talent or Inescapable Spark talent",
            )];
            patch(body, &changes);
            patch(requirement, &changes);
        }
        "Calm Appeal" if activation == "∞" => {
            *activation = "★".into();
            patch(body, &[("**Activation:** ∞", "**Activation:** ★")]);
        }
        "Decisive Command" => patch(
            body,
            &[
                (
                    "gain a command die, which begins as a d4.",
                    "gain a command die, which starts at d4 and can grow to d12 at most.",
                ),
                (
                    "gain a command die.",
                    "gain a command die, which starts at d4 and can grow to d12 at most.",
                ),
            ],
        ),
        "Reactive Strike" => patch(
            body,
            &[(
                "make a melee weapon attack against",
                "make a melee weapon attack or unarmed attack against",
            )],
        ),
        "Unarmed Attacks" => {
            if let Some(start) = body.find("You can make an unarmed attack even if each")
                && let Some(end) = body[start..].find("offhand attack.")
            {
                body.replace_range(start..start+end+"offhand attack.".len(),"Even with both hands full, you can attack unarmed. Assign the attack to one hand, even for a kick or headbutt. For a Strike, that hand can’t also make another Strike with a weapon it holds.");
            }
        }
        "Falling" if !body.contains("jump") => {
            if let Some(i) = body.find("10 feet you fell.") {
                body.insert_str(
                    i + "10 feet you fell.".len(),
                    " A jump beyond 10 feet granted by an ability doesn’t count as a fall.",
                );
            }
        }
        "Horse" => patch(body, &[("Small Animal", "Large Animal")]),
        "Chull" if body.contains("Pincer") => patch(body, &[("7 (1d6 + 4)", "9 (1d6 + 6)")]),
        "Mink" => patch(
            body,
            &[("Attack +3", "Attack +4"), ("5 (1d4 + 3)", "6 (1d4 + 4)")],
        ),
        "Windrunner" => patch(body, &[("bond with windspren", "bond with honorspren")]),
        _ => {}
    }
    if body.contains("### Axehind") {
        patch(
            body,
            &[
                (
                    "Reduce their movement rate by 5 feet",
                    "Reduce their movement rate by 10 feet",
                ),
                (
                    "Remove the Aquatic feature",
                    "Remove their swim movement rate",
                ),
            ],
        );
    }
}

pub fn adventure(source: &str, notes: &mut [Note]) {
    for n in notes {
        let body = &mut n.body;
        match source {
            "Stonewalkers" => {
                patch(
                    body,
                    &[
                        (
                            "[Opportunity] | A heavy-laden cart",
                            "[Complication] | A heavy-laden cart",
                        ),
                        (
                            "[Complication] | Vedolin trips",
                            "[Opportunity] | Vedolin trips",
                        ),
                        (
                            "[Complication] | **Vedolin** trips",
                            "[Opportunity] | **Vedolin** trips",
                        ),
                        (
                            "recognizes the vision as Rathalas",
                            "recognizes Rathalas from the description",
                        ),
                        (
                            "proceed through the war-torn lands of Greater Hexi",
                            "travel to Emul’s war-torn border",
                        ),
                        ("preventing nascent Heralds", "preventing nascent Radiants"),
                        (
                            "decline of the Truthwatchers",
                            "decline of the Eyes of Pala",
                        ),
                        (
                            "wield Gravitation and Division to devastating effect",
                            "wield Gravitation to devastating effect",
                        ),
                    ],
                );
            }
            "Stormlight Scenarios" => patch(
                body,
                &[("Shinovar cultural expertise", "Shin cultural expertise")],
            ),
            _ => continue,
        }
        if matches!(n.kind, "module" | "introduction") && !body.contains(URL) {
            *body += &format!("\n\n{}\n", reference());
        }
    }
}

// Search across PDF line breaks without flattening unrelated raw YAML fields.
fn patch_pdf(field: &mut String, changes: &[(&str, &str)]) {
    let flat = crate::structure::unwrap_pdf_lines(field).replace('\u{a0}', " ");
    if changes.iter().any(|(old, _)| flat.contains(old)) {
        *field = flat;
        patch(field, changes);
    }
}

pub fn adversary(source: &str, b: &mut Beast) {
    if !matches!(source, "stonewalkers" | "stormlight-worldguide") {
        return;
    }
    let world = source == "stormlight-worldguide";
    let name = b.name.as_str();
    if world {
        match name {
            "Socialite" if !b.spiritual_skills.iter().any(|s| s.name == "Insight") => {
                b.spiritual_skills.push(Skill {
                    name: "Insight".into(),
                    value: "5".into(),
                })
            }
            "Dustbringer of the Second Ideal" => {
                if let Some(d) = &mut b.deflect
                    && d.desc == "chain"
                {
                    d.desc = "Abrasion".into();
                }
            }
            "Husked One" => {
                for skill in &mut b.invested_skills {
                    patch(&mut skill.name, &[("Transformation", "Transportation")]);
                }
            }
            _ => {}
        }
        if let Some(effect) = &mut b.complication {
            match name {
                "Deepest One" => {
                    patch_pdf(effect, &[("their features or actions", "their actions")])
                }
                "Flowing One" => patch_pdf(
                    effect,
                    &[(
                        "remove the focus costs",
                        "remove the Investiture and focus costs",
                    )],
                ),
                "Focused One" => patch_pdf(
                    effect,
                    &[("without spending focus", "without spending Investiture")],
                ),
                _ if name.starts_with("Dustbringer of") => patch_pdf(
                    effect,
                    &[(
                        "remove the Investiture cost from",
                        "remove the Investiture and focus costs from",
                    )],
                ),
                _ => {}
            }
        }
        for effect in b.complication.iter_mut().chain(b.opportunity.iter_mut()) {
            match name {
                "Yu-Nerig" => patch_pdf(effect, &[("Vital Toss", "Vital Slam")]),
                "Skybreaker of the Fourth Ideal" => {
                    patch_pdf(effect, &[("Distant Decay", "Inescapable Decay")])
                }
                _ if name.starts_with("Dustbringer of") => {
                    patch_pdf(effect, &[("Decaying Touch", "Inescapable Decay")])
                }
                _ => {}
            }
        }
    } else if name == "Axehound" {
        b.role = Role::Minion;
    } else if name == "Lilinum" {
        for skill in &mut b.physical_skills {
            if skill.name == "Light Weaponry" && skill.value == "7" {
                skill.name = "Heavy Weaponry".into();
                skill.value = "5".into();
            }
        }
    }
    for action in b
        .actions
        .iter_mut()
        .chain(b.action_sections.iter_mut().flat_map(|s| &mut s.actions))
    {
        let key = action.name.split(" (").next().unwrap();
        let d = &mut action.desc;
        match (world, name, key) {
            (_, "Duelist Shardbearer", "Strike: Shardblade") => {
                patch_pdf(d, &[("22 (2d8 + 6)", "15 (2d8 + 6)")])
            }
            (true, "Chasmfiend", "Strike: Claws") => {
                patch_pdf(d, &[("impact damage", "keen damage")])
            }
            (true, "Chull", "Strike: Pincer") => patch_pdf(d, &[("Attack +4,", "Attack +6,")]),
            (true, "Expert", "Strike: Improvised Weapon") => {
                patch_pdf(d, &[("3 (1d4 + 2)", "4 (1d4 + 2)")])
            }
            (true, n, "Decaying Touch") if n.starts_with("Dustbringer of") => {
                patch(&mut action.name, &[("Decaying Touch", "Inescapable Decay")])
            }
            (
                true,
                "Dustbringer of the Fourth Ideal",
                "Strike: Shardblade" | "Strike: Shortbow",
            ) => patch_pdf(d, &[("+ 10)", "+ 10*)")]),
            (true, "Altered One", "Strike: Knife") => {
                patch_pdf(d, &[("(2d4) damage", "(2d4) vital damage")])
            }
            (true, "Midnight Essence", "Strike: Formed Weapon") => patch_pdf(
                d,
                &[(
                    "conditions on the target:",
                    "conditions on the target until the start of the Midnight Essence’s next turn:",
                )],
            ),
            (true, "Ryshadium", "Loyal Companion") => patch_pdf(
                d,
                &[("Move action as ▷.", "Move action as ▷ once per turn.")],
            ),
            (true, "Elite Shardbearer", "Strike: Shardblade") => {
                patch_pdf(d, &[("22 (2d8 + 10*)", "19 (2d8 + 10*)")])
            }
            (true, "Skybreaker of the Second Ideal", "Lashing Shot") => patch_pdf(
                d,
                &[("9 (2d8)", "6 (2d6)"), ("15 (2d8 + 6)", "13 (2d6 + 6)")],
            ),
            (true, "Skybreaker of the Second Ideal", "Offensive Gravitation") => {
                patch_pdf(d, &[("9 (2d8) impact", "7 (2d6) impact")])
            }
            (true, "Skybreaker of the Fourth Ideal", "Strike: Shardblade") => {
                patch_pdf(d, &[("+ 9)", "+ 9*)")])
            }
            (true, "Skybreaker of the Fourth Ideal", "Inescapable Decay") => {
                patch_pdf(d, &[("Attack +8,", "Attack +8 vs. Spiritual,")])
            }
            (true, "Skybreaker of the Fourth Ideal", "Lashing Shot") => patch_pdf(
                d,
                &[(
                    "one target. Graze:",
                    "one target. The Skybreaker launches an unattended object of Huge size or smaller at the target by touching it. Graze:",
                )],
            ),
            (false, "Dustbringer of the Second Ideal", "Decaying Touch") => {
                patch_pdf(d, &[("Attack +6,", "Attack +6 vs. Spiritual,")])
            }
            (false, "Dustbringer of the Second Ideal", "Skate") => patch(
                &mut action.name,
                &[("Costs 1 Investiture", "Costs 2 Focus")],
            ),
            (false, "Lilinum", "Strike: Shardblade") => patch_pdf(
                d,
                &[
                    ("Attack +7,", "Attack +5,"),
                    ("8 (2d8)", "9 (2d8)"),
                    ("15 (2d8 + 7)", "13 (2d8 + 5)"),
                ],
            ),
            (false, "Skybreaker of the Second Ideal", "Regenerate") => {
                patch_pdf(d, &[("The Dustbringer", "The Skybreaker")])
            }
            (false, "Stormform Regal", "Strike: Shortspear") => {
                patch_pdf(d, &[("reach 5 ft. or range 20 ft.", "reach 5 ft.")])
            }
            (false, "Warform Singer", "Strike: Shortbow") => {
                patch_pdf(d, &[("range 100 ft.", "range 80/320 ft.")])
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn written_and_graph_requirements_change_together() {
        let mut req = "Spark Sending talent or Gout of Flame talent".to_owned();
        let mut body = format!("**Prerequisite:** {req}");
        for _ in 0..2 {
            handbook("Unleashed Entropy", &mut body, &mut req, &mut String::new());
            assert!(req.contains("Inescapable Spark"));
            assert!(!req.contains("Spark Sending"));
            assert!(body.ends_with(&req));
        }
    }
    #[test]
    fn companion_role_changes_only_in_matching_rows() {
        let mut body="| PC Tier | Role and Number |\n| 4 | 2 Minions or 1 Standard | Standard: +2 |\nStandard equipment".to_owned();
        handbook(
            "Companions",
            &mut body,
            &mut String::new(),
            &mut String::new(),
        );
        assert!(body.contains("1 Rival | Rival:"));
        assert!(body.ends_with("Standard equipment"));
    }
    #[test]
    fn symbol_swap_is_idempotent_and_book_specific() {
        let mut n = Note::new("Example", "scene", "sample".into(), 0, 1, 52);
        n.body =
            "| [Opportunity] | A heavy-laden cart |\n| [Complication] | Vedolin trips |".into();
        let mut notes = [n];
        adventure("Other", &mut notes);
        assert!(notes[0].body.starts_with("| [Opportunity]"));
        for _ in 0..2 {
            adventure("Stonewalkers", &mut notes);
            assert!(notes[0].body.starts_with("| [Complication]"));
            assert!(notes[0].body.contains("[Opportunity] | Vedolin"));
        }
    }
    #[test]
    fn handles_split_pdf_phrases() {
        let mut text = "Distant \nDecay".to_owned();
        patch_pdf(&mut text, &[("Distant Decay", "Inescapable Decay")]);
        assert_eq!(text, "Inescapable Decay");
    }
}
