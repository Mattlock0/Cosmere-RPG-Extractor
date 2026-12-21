use std::str::FromStr;

#[cfg(test)]
use insta::assert_debug_snapshot;
use nom::Parser as _;
use nom::branch::*;
use nom::bytes::complete::{take_until, take_while};
use nom::bytes::tag_no_case as tag;
use nom::character::complete::*;
use nom::combinator::*;
use nom::error::{Context, context};
use nom::multi::*;
use nom::sequence::*;
use nom_language::error::{VerboseError, convert_error};

use crate::structure::*;

type IResult<'a, T> = nom::IResult<&'a str, T, VerboseError<&'a str>>;

// trait alias because real ones aren't a thing: https://github.com/rust-lang/rust/issues/41517
trait Parser<'a, O>: nom::Parser<&'a str, Output = O, Error = VerboseError<&'a str>> + Sized {
    fn context(self, c: &'static str) -> Context<Self> {
        context(c, self)
    }
    fn trim(self) -> impl nom::Parser<&'a str, Output = &'a str, Error = VerboseError<&'a str>>
    where
        O: Into<&'a str>,
    {
        self.map(|i| i.into().trim())
    }

    fn conv<T: From<O>>(
        self,
    ) -> impl nom::Parser<&'a str, Output = T, Error = VerboseError<&'a str>> {
        into(self)
    }
}
impl<'a, P, O> Parser<'a, O> for P where
    P: nom::Parser<&'a str, Output = O, Error = VerboseError<&'a str>>
{
}

pub fn parse_page(out: &str) -> Vec<Beast> {
    many0(beast_with_pretext.context("beast"))
        .parse_complete(out)
        .map_err(|e| e.map(|e| panic!("{}", convert_error(out, e))))
        .unwrap()
        .1
}

fn dbg_dmp<'a, O>(mut parser: impl Parser<'a, O>, context: &'static str) -> impl Parser<'a, O> {
    move |i| match parser.parse_complete(i) {
        Ok(o) => Ok(o),
        Err(e) => {
            eprintln!("{context}({e:#}): {i}");
            Err(e)
        }
    }
}

fn number(i: &str) -> IResult<u64> {
    digit1.map_res(u64::from_str).parse_complete(i)
}

fn leading_ws<'a, O>(parser: impl Parser<'a, O>) -> impl Parser<'a, O> {
    preceded(take_while(char::is_whitespace), parser)
}

fn number_in_feet(s: &str) -> IResult<u64> {
    terminated(
        number,
        leading_ws(alt((
            tag("feet"),
            terminated(tag("ft"), opt(preceded(space0, char('.')))),
        ))),
    )
    .parse_complete(s)
}

fn named_value<'a, O>(name: &'static str, parser: impl Parser<'a, O>) -> impl Parser<'a, O> {
    preceded(
        (tag(name), cut(leading_ws(char(':')))),
        cut(leading_ws(parser)),
    )
    .context(name)
}

fn languages(s: &str) -> IResult<Vec<String>> {
    let (s, text) = recognize(many1(leading_ws(verify(
        nom::bytes::complete::take_while1(|c: char| !c.is_whitespace()),
        |word: &str| !matches!(word, "features" | "actions" | "traits"),
    ))))
    .parse_complete(s)?;
    // Commas in a sentence about comprehension aren't language separators.
    let items = if text.starts_with(char::is_uppercase) {
        text.split(',').map(|item| item.trim().to_owned()).collect()
    } else {
        vec![text.to_owned()]
    };
    Ok((s, items))
}

fn parenthesized<'a, T>(value: impl Parser<'a, T>) -> impl Parser<'a, T> {
    delimited(leading_ws(char('(')), value, leading_ws(char(')')))
}

fn named_value_with_paren<'a, T, P: Into<String>>(
    name: &'static str,
    value: impl Parser<'a, T>,
    parenthesized_value: impl Parser<'a, P>,
) -> impl Parser<'a, DescValue<T>> {
    named_value(
        name,
        (leading_ws(value), parenthesized(parenthesized_value)),
    )
    .map(|(value, desc)| DescValue {
        value,
        desc: desc.into(),
    })
}

fn immunities(s: &str) -> IResult<Vec<String>> {
    named_value(
        "Immunities",
        separated_list0(
            leading_ws(char(',')),
            leading_ws(into(recognize(separated_list1(space1, alpha1)))),
        ),
    )
    .parse_complete(s)
}

fn beast_with_pretext(s: &str) -> IResult<Beast> {
    let (s, (name, tier, role, size, kind)) = find_head(s)?;
    let (s, (attributes, defenses)) = attributes(s)?;
    let (s, health) = leading_ws(health).parse_complete(s)?;
    // Focus: 3
    let (s, focus) = leading_ws(named_value("Focus", number)).parse_complete(s)?;
    // Investiture: 0
    let (s, investiture) = leading_ws(named_value("investiture", number)).parse_complete(s)?;
    let (s, deflect) = leading_ws(opt(named_value(
        "Deflect",
        (number, not_line_ending).map(|(value, desc)| {
            let desc = desc.trim();
            let desc = desc
                .strip_prefix('(')
                .and_then(|desc| desc.strip_suffix(')'))
                .unwrap_or(desc);
            DescValue {
                value,
                desc: desc.to_owned(),
            }
        }),
    )))
    .parse_complete(s)?;
    let (s, movement) = leading_ws(named_value("Movement", movement)).parse_complete(s)?;
    // Immunities can appear on either side of Senses.
    let (s, before) = opt(leading_ws(immunities)).parse_complete(s)?;
    let (s, mut senses) = leading_ws(named_value_with_paren(
        "Senses",
        number_in_feet,
        take_until(")").trim(),
    ))
    .parse_complete(s)?;
    let (s, extra) = opt(preceded(char(';'), not_line_ending)).parse_complete(s)?;
    if let Some(extra) = extra {
        senses.desc.push_str("; ");
        senses.desc.push_str(extra.trim());
    }
    let (s, after) = opt(leading_ws(immunities)).parse_complete(s)?;
    let immunities = before.or(after).unwrap_or_default();
    let skills = |name| leading_ws(opt(skill_group(name))).map(|o| o.unwrap_or_default());
    let (s, physical_skills) = skills("Physical Skills").parse_complete(s)?;
    let (s, cognitive_skills) = skills("Cognitive Skills").parse_complete(s)?;
    let (s, spiritual_skills) = skills("Spiritual Skills").parse_complete(s)?;
    let (s, invested_groups) = many0(leading_ws(alt((
        skill_group("Invested Skills"),
        skill_group("Surge Skills"),
        skill_group("Surges"),
        metallic_art_skill_group("Metallic Art Skills"),
        metallic_art_skill_group("Metallic Arts Skills"),
    ))))
    .parse_complete(s)?;
    let invested_skills = invested_groups.into_iter().flatten().collect();
    let (s, languages) = opt(leading_ws(named_value("Languages", languages))).parse_complete(s)?;

    let (s, features) = leading_ws(opt(preceded(
        // Not clear if there is a difference, probably the same thing
        tag("features").or(tag("traits")),
        many0(leading_ws(verify(dbg_dmp(feature, "feature"), |f| {
            f.name != "actions"
        }))),
    )))
    .parse_complete(s)?;

    let (s, actions) =
        leading_ws(opt(preceded(tag("actions"), many0(leading_ws(action))))).parse_complete(s)?;
    let (s, action_sections) = many0(leading_ws(action_section)).parse_complete(s)?;

    let (s, (opportunity, complication)) =
        leading_ws(cut(opportunities_and_complications)).parse_complete(s)?;

    Ok((
        s,
        Beast {
            name,
            tier,
            role,
            size,
            kind,
            attributes,
            defenses,
            health,
            focus,
            investiture,
            deflect,
            movement,
            senses,
            immunities,
            physical_skills,
            cognitive_skills,
            spiritual_skills,
            invested_skills,
            languages,
            features: features.unwrap_or_default(),
            actions: actions.unwrap_or_default(),
            action_sections,
            opportunity,
            complication,
        },
    ))
}

/// ```text
/// Health: 22 (18–26)
/// ```
fn health(s: &str) -> IResult<Ranged> {
    preceded(
        tag("Health:"),
        (
            leading_ws(number),
            delimited(
                leading_ws(char('(')),
                separated_pair(
                    leading_ws(number),
                    leading_ws(one_of("-–")),
                    leading_ws(number),
                ),
                leading_ws(char(')')),
            ),
        ),
    )
    .context("health")
    .map(|(value, (min, max))| Ranged { value, min, max })
    .parse_complete(s)
}

/// ```text
/// 15 ft., swim 30 ft. (30 ft. while Investiture is 0)
/// ```
fn movement(s: &str) -> IResult<Movement> {
    (
        leading_ws(number_in_feet),
        many0(preceded(
            leading_ws(char(',')),
            (leading_ws(into(alpha1)), leading_ws(number_in_feet))
                .map(|(desc, value)| DescValue { value, desc }),
        )),
        opt(alt((
            parenthesized(into(take_until(")").trim())),
            verify(not_line_ending.trim().conv::<String>(), |desc: &String| {
                !desc.is_empty()
            }),
        ))),
    )
        .map(|(value, extra, desc)| Movement { value, extra, desc })
        .parse_complete(s)
}

/// ```text
///    Physical     Cognitive     Spiritual
/// str  def  spd  int  def  wil  awa  def  pre
/// 1  14  3  0  11  1  3  16  3
/// ```
fn attributes(s: &str) -> IResult<(Attributes, Defenses)> {
    let (
        s,
        (
            _ignored_attributes_header,
            (
                strength,
                physical_defense,
                speed,
                intellect,
                cognitive_defense,
                willpower,
                awareness,
                spiritual_defense,
                presence,
            ),
        ),
    ) = many_till(
        anychar.map(|_| ()),
        (
            leading_ws(recognize((digit1, opt(char('*')))).conv()),
            leading_ws(recognize((digit1, opt(char('*')))).conv()),
            leading_ws(recognize((digit1, opt(char('*')))).conv()),
            leading_ws(recognize((digit1, opt(char('*')))).conv()),
            leading_ws(recognize((digit1, opt(char('*')))).conv()),
            leading_ws(recognize((digit1, opt(char('*')))).conv()),
            leading_ws(recognize((digit1, opt(char('*')))).conv()),
            leading_ws(recognize((digit1, opt(char('*')))).conv()),
            leading_ws(recognize((digit1, opt(char('*')))).conv()),
        ),
    )
    .context("attributes")
    .parse_complete(s)?;
    Ok((
        s,
        (
            Attributes {
                strength,
                speed,
                intellect,
                willpower,
                awareness,
                presence,
            },
            Defenses {
                physical: physical_defense,
                cognitive: cognitive_defense,
                spiritual: spiritual_defense,
            },
        ),
    ))
}

/// ```text
/// [...]
/// Swordmaster Ardent
/// Tier 1 Rival – Medium Humanoid
/// ```
fn find_head(s: &str) -> IResult<(String, Option<u64>, Role, Option<String>, String)> {
    let (s, (_ignored_pretext, (title, (tier, role)))) =
        many_till(anychar.map(|_| ()), statblock_head)
            .context("find beast")
            .parse_complete(s)?;
    let (s, _dash) = (multispace0, one_of("–-"), multispace0)
        .context("dash before size")
        .parse_complete(s)?;
    let (s, size_kind) = opt((
        recognize(separated_list1(tag(" or "), alpha1.map_res(Size::from_str)))
            .conv()
            .context("size"),
        preceded(space1, not_line_ending.trim().conv()).context("kind"),
    ))
    .parse_complete(s)?;
    if let Some((size, kind)) = size_kind {
        Ok((s, (title, tier, role, Some(size), kind)))
    } else {
        let (s, kind) = into(take_until("\n").trim()).parse_complete(s)?;
        Ok((s, (title, tier, role, None, kind)))
    }
}

fn statblock_head(s: &str) -> IResult<(String, (Option<u64>, Role))> {
    (
        terminated(into(title.trim()), multispace1),
        alt((
            (tier, space1, role).map(|(tier, _, role)| (Some(tier), role)),
            tag("Special Companion").map(|_| (None, Role::SpecialCompanion)),
        )),
    )
        .parse_complete(s)
}

fn title(i: &str) -> IResult<&str> {
    not_line_ending(i)
}

fn tier(i: &str) -> IResult<u64> {
    (tag("Tier"), space1, number)
        .map(|(_, _, d)| d)
        .parse_complete(i)
}

fn role(i: &str) -> IResult<Role> {
    alpha1.map_res(Role::from_str).parse_complete(i)
}

fn skill_group<'a>(name: &'static str) -> impl Parser<'a, Vec<Skill>> {
    named_value(
        name,
        terminated(
            separated_list0(leading_ws(char(',')), leading_ws(skill)),
            opt(char(',')),
        ),
    )
}

fn metallic_art_skill_group<'a>(name: &'static str) -> impl Parser<'a, Vec<Skill>> {
    skill_group(name).map(|mut skills| {
        for skill in &mut skills {
            skill.name.retain(|c| !c.is_whitespace());
        }
        skills
    })
}

fn skill(s: &str) -> IResult<Skill> {
    (
        many(
            1..,
            recognize(leading_ws((
                alpha1,
                opt(terminated(char('-'), multispace1)),
            ))),
        ),
        leading_ws(
            preceded(
                tag("+"),
                recognize((
                    (leading_ws(digit1), opt(char('*'))),
                    opt(parenthesized(take_until(")"))),
                )),
            )
            .conv(),
        ),
    )
        .map(|(mut name, value): (String, String)| {
            name.truncate(name.trim_end().len());
            name = crate::structure::unwrap_pdf_lines(&name);
            Skill {
                name,
                value: crate::structure::unwrap_pdf_lines(&value),
            }
        })
        .parse_complete(s)
}

fn feature(s: &str) -> IResult<Feature> {
    let paragraph = s.split_once("\n\n").map_or(s, |(first, _)| first);
    // Keep expressive punctuation in the title, but strip the usual separator.
    let end_of_name = paragraph
        .find(['.', '!', '?'])
        .map_or(paragraph.len(), |i| {
            if paragraph.as_bytes()[i] == b'.' {
                i
            } else {
                i + 1
            }
        });
    let (name, s) = s.split_at(end_of_name);
    let name = name.trim().to_owned();
    let (s, desc) = into(preceded(many0(tag(".").or(space1)), take_until("\n\n").or(rest)).trim())
        .parse_complete(s)?;
    Ok((s, Feature { name, desc }))
}

#[test]
fn test_feature() {
    let (rest, feature) = feature("Hello. Test.\n\n").unwrap();
    assert_eq!(rest, "\n\n");
    assert_eq!(
        feature,
        Feature {
            name: "Hello".to_string(),
            desc: "Test.".to_string()
        }
    );
}

fn action_activation(s: &str) -> IResult<Activation> {
    alpha1
        .or(recognize(many1_count(one_of("▷▶↩⮌∞★"))))
        .map_res(Activation::from_str)
        .parse_complete(s)
}

fn action_heading(s: &str) -> IResult<&str> {
    verify(take_until("\n\n"), |title: &str| {
        !title.contains('\n') && title.trim().to_ascii_lowercase().ends_with(" actions")
    })
    .parse_complete(s)
}

fn action_section(s: &str) -> IResult<ActionSection> {
    let (s, title) = action_heading(s)?;
    let s = s.trim_start();
    let (s, desc) = if action_activation(s).is_ok() {
        (s, None)
    } else {
        let (s, intro) = take_until("\n\n").parse_complete(s)?;
        (s, Some(intro.trim().to_owned()))
    };
    let (s, actions) = many1(leading_ws(action)).parse_complete(s)?;
    Ok((
        s,
        ActionSection {
            title: title.trim().to_owned(),
            desc,
            actions,
        },
    ))
}

fn page_footer(paragraph: &str) -> bool {
    let footer = paragraph.trim();
    !footer.contains('\n')
        && footer.rsplit_once(' ').is_some_and(|(label, page)| {
            page.parse::<u32>().is_ok()
                && label.split_whitespace().all(|word| {
                    word.starts_with(char::is_uppercase) && word.chars().all(char::is_alphabetic)
                })
        })
}

fn skip_page_footer(s: &str) -> &str {
    s.split_once("\n\n")
        .filter(|(paragraph, _)| page_footer(paragraph))
        .map_or(s, |(_, rest)| rest.trim_start())
}

fn action_paragraph(s: &str) -> (&str, &str) {
    let mut end = s.find("\n\n").unwrap_or(s.len());
    for (index, _) in s[..end].match_indices('\n') {
        let next = s[index + 1..].trim_start();
        if s[..index].trim_end().ends_with('.')
            && next.starts_with(['▶', '▷', '↩', '↻', '⮌', '∞', '★'])
            && action_activation(next)
                .is_ok_and(|(rest, _)| rest.trim_start().starts_with(char::is_uppercase))
        {
            end = index;
            break;
        }
    }
    (&s[end..], &s[..end])
}

fn action(s: &str) -> IResult<Action> {
    let s = skip_page_footer(s);
    // A heading such as "special actions" starts with a valid activation.
    let (s, _) = not(action_heading).parse_complete(s)?;
    // next action should be separated by a double linebreak, if this yields
    // errors, find a better heuristic.
    let (s, activation) = action_activation(s)?;
    let (s, _) = space0(s)?;
    let heading = s.split("\n\n").next().unwrap_or(s);
    let mut end_of_name = heading.find(['.', '!', '?']).unwrap_or(heading.len());
    if heading
        .as_bytes()
        .get(end_of_name)
        .is_some_and(|c| matches!(c, b'!' | b'?'))
    {
        end_of_name += 1;
        let remainder = &heading[end_of_name..];
        if remainder.trim_start().starts_with('(') {
            if let Some(close) = remainder.find(')') {
                end_of_name += close + 1;
            }
        }
    }
    let (name, s) = s.split_at(end_of_name);
    let name =
        crate::structure::unwrap_pdf_lines(name.trim()).replace("Inves titure", "Investiture");
    let (description, _) = many0(tag(".").or(space1)).parse_complete(s)?;
    let (mut tail, mut paragraph) = action_paragraph(description);

    // Column breaks, lists of choices and indented follow-ups can all
    // introduce blank lines within the same action.
    loop {
        let next = tail.trim_start();
        let continuation_before_action = next.split_once("\n\n").is_some_and(|(_, rest)| {
            let rest = rest.trim_start();
            action_activation(rest).is_ok() || rest.starts_with(OPPORTUNITIES)
        });
        if next.is_empty()
            || action_activation(next).is_ok()
            || action_heading(next).is_ok()
            || next
                .split("\n\n")
                .next()
                .is_some_and(|p| !p.contains('\n') && p.trim_end().ends_with(" Tactics"))
            || next.starts_with("Appendix ")
            || next.starts_with("Chapter ")
            || page_footer(next.split("\n\n").next().unwrap_or_default())
            || next
                .lines()
                .next()
                .is_some_and(|line| line.trim().eq_ignore_ascii_case(OPPORTUNITIES))
            || !(paragraph.contains('◆')
                || paragraph.ends_with(' ')
                || paragraph.trim_end().ends_with(':')
                || continuation_before_action
                || tail.starts_with("\n\n "))
            || statblock_head(next).is_ok()
        {
            break;
        }
        (tail, paragraph) = action_paragraph(next);
    }
    let description = &description[..description.len() - tail.len()];
    Ok((
        tail,
        Action {
            activation,
            name,
            desc: description.trim().into(),
        },
    ))
}

const OPPORTUNITIES: &str = "opportunities and complications";

fn opportunities_and_complications(s: &str) -> IResult<(Option<String>, Option<String>)> {
    let s = skip_page_footer(s);
    let (s, header) = opt(tag(OPPORTUNITIES)).parse_complete(s)?;
    if header.is_none() {
        return Ok((s, (None, None)));
    }

    let (s, _) = take_until("\nOpportunity.")
        .or(take_until("\nOpportunity ."))
        .or(take_until("\nOpportunity"))
        .parse_complete(s)?;
    let (s, opportunity): (_, String) = leading_ws(preceded(
        (tag("Opportunity"), space0, opt(char('.'))),
        leading_ws(into(take_until("\nComplication").trim())),
    ))
    .parse_complete(s)?;
    let (s, complication): (_, String) = leading_ws(preceded(
        (tag("Complication"), space0, opt(char('.'))),
        leading_ws(into(take_until("\n\n").or(rest).trim())),
    ))
    .parse_complete(s)?;
    // The labelled outcome identifies the plot die glyph when a vector is missed.
    let opportunity = opportunity.replace("spend  ", "spend #OPPORTUNITY# ");
    let complication = complication.replace("spend  ", "spend #COMPLICATION# ");
    Ok((s, (Some(opportunity), Some(complication))))
}

#[test]
fn named_and_symbol_activations() {
    for (label, symbol, expected) in [
        ("one", "▶", Activation::One),
        ("two", "▶▶", Activation::Two),
        ("three", "▶▶▶", Activation::Three),
        ("four", "▶▶▶▶", Activation::Four),
        ("five", "▶▶▶▶▶", Activation::Five),
        ("free", "▷", Activation::Free),
        ("reaction", "⮌", Activation::Reaction),
        ("passive", "∞", Activation::Passive),
        ("special", "★", Activation::Special),
    ] {
        assert_eq!(expected.to_string(), symbol);
        for prefix in [label, symbol] {
            let (_, parsed) = action(&format!("{prefix} Example. Description.")).unwrap();
            assert_eq!(parsed.activation, expected);
            assert_eq!(parsed.name, "Example");
            assert!(
                yaml_serde::to_string(&parsed)
                    .unwrap()
                    .starts_with(&format!("activation: {expected:?}"))
            );
        }
    }
    assert_eq!(action_activation("↩").unwrap().1, Activation::Reaction);
}

#[test]
fn test_action() {
    let (rest, feature) = action("▶▶ Hello. Test.\n\n").unwrap();
    assert_eq!(rest, "\n\n");
    assert_eq!(
        feature,
        Action {
            name: "Hello".to_string(),
            desc: "Test.".to_string(),
            activation: Activation::Two
        }
    );
}

#[test]
fn action_continuations_stop_at_sections() {
    let (_, last) = action("▶ Wait. Pause. \n\n Chapter 8: Bestiary 123").unwrap();
    assert_eq!(last.desc, "Pause.");
    let (_, last) = action("▶ Wait. Pause. \n\n Adversaries 7\n\nARTIST").unwrap();
    assert_eq!(last.desc, "Pause.");
    let (remaining, first) = action("▶ Wait. Pause.\n\n Adversaries 7\n\n▶▶ Move. Walk.").unwrap();
    assert_eq!(first.desc, "Pause.");
    let (_, second) = action(remaining.trim_start()).unwrap();
    assert_eq!(second.name, "Move");
    for (first, more) in [
        ("Choose one:", "First. Move.\nSecond. Wait."),
        ("Move until ", "the next turn.\n\n If blocked, wait."),
    ] {
        let text = format!(
            "▶ Move. {first}\n\n{more}\n\n▷ Rest. Wait. \n\nopportunities and complications"
        );
        let (remaining, parsed) = action(&text).unwrap();
        assert!(parsed.desc.ends_with(more));
        let (remaining, _) = action(remaining.trim_start()).unwrap();
        assert_eq!(remaining.trim(), "opportunities and complications");
    }
}

#[test]
fn action_continuation_and_final_outcome_at_page_end() {
    let text = "▶ First. Choose one:\n\nChoice A. Move.\nChoice B. Wait.\n\nThis effect ends next turn.\n\n▶▶ Second. Rest.\n\nopportunities and complications\n\nOpportunity. Move.\nComplication. Wait.";
    let (remaining, first) = action(text).unwrap();
    assert!(first.desc.ends_with("This effect ends next turn."));
    let (remaining, second) = action(remaining.trim_start()).unwrap();
    assert_eq!(second.activation, Activation::Two);
    let (_, (opportunity, complication)) =
        opportunities_and_complications(remaining.trim_start()).unwrap();
    assert_eq!(opportunity.as_deref(), Some("Move."));
    assert_eq!(complication.as_deref(), Some("Wait."));
}

#[test]
fn special_companions_preserve_absent_tier_and_separate_statblocks() {
    let block = "Special Companion – Small Animal\nPhysical Cognitive Spiritual\nstr def spd int def wil awa def pre\n1 14 3 0 11 1 3 16 3\n\nHealth: 18 (14–22) Focus: 2 Investiture: 0\nMovement: 30 ft.\nSenses: 20 ft. (sight)\n\nactions\n\n▶ Watch. Look closely.";
    let entries = parse_page(&format!("Scout\n{block}\n\nGuard\n{block}"));
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].tier, None);
    assert_eq!(entries[0].role, Role::SpecialCompanion);
    assert_eq!(entries[0].actions.len(), 1);
    assert_eq!(entries[1].name, "Guard");
    assert!(entries[0].to_yaml().contains("role: Special Companion"));
}

#[test]
fn conditional_actions_between_regular_actions_and_outcomes() {
    let parsed = parse_page(
        "Scout
Tier 1 Rival – Medium Humanoid
 Physical Cognitive Spiritual
 str def spd int def wil awa def pre
 1 14 3 0 11 1 3 16 3

Health: 18 (19–36) Focus: 2 Investiture: 3

Movement: 30 ft.
Senses: 20 ft. (sight)
Spiritual Skills: Seeing +5,
Surges: Light +4 (1 rank)
Languages: Alethi

actions

▶ Watch . Look around.

third ideal actions

After an oath, gain these actions:

▶ Signal . Call out.

▷ Hide . Take cover.

special actions

↩ Return . Come back.

opportunities and complications

An enemy gains an
Opportunity or Complication here:

Opportunity . Gain focus.
Complication . Lose focus.

Scout Tactics",
    );
    let scout = &parsed[0];
    assert_eq!(scout.invested_skills.len(), 1);
    assert_eq!(scout.actions.len(), 1);
    assert_eq!(scout.action_sections.len(), 2);
    assert_eq!(scout.action_sections[0].title, "third ideal actions");
    assert_eq!(
        scout.action_sections[0].desc.as_deref(),
        Some("After an oath, gain these actions:")
    );
    assert_eq!(scout.action_sections[0].actions.len(), 2);
    assert_eq!(scout.action_sections[1].desc, None);
    assert_eq!(
        scout.action_sections[1].actions[0].activation,
        Activation::Reaction
    );
    assert_eq!(scout.opportunity.as_deref(), Some("Gain focus."));
    assert_eq!(scout.complication.as_deref(), Some("Lose focus."));
}

#[test]
fn language_descriptions_keep_their_commas() {
    let sentence = "understands speech, but cannot speak";
    assert_eq!(languages(sentence).unwrap().1, [sentence]);
}

#[test]
fn variant_stat_lines_do_not_hide_later_sections() {
    let text = "Lookout
Tier 1 Rival – Large or Huge Animal
 Physical Cognitive Spiritual
 str def spd int def wil awa def pre
 1 14 3 0 11 1 3 16 3

Health: 18 (14–22) Focus: 2 Investiture: 0
Movement: 30 ft.
Immunities: Stunned, Prone
Senses: 10 ft. (sight); 40 ft. in darkness
Physical Skills: Running +4
Languages: Alethi, Iriali

features

Look Out! Warn nearby allies.

actions

▶ Run. Move away.";
    let parsed = parse_page(text);
    assert_eq!(parsed.len(), 1);
    let adversary = &parsed[0];
    assert_eq!(adversary.kind, "Animal");
    assert_eq!(adversary.size.as_deref(), Some("Large or Huge"));
    assert_eq!(adversary.immunities, ["Stunned", "Prone"]);
    assert_eq!(adversary.senses.desc, "sight; 40 ft. in darkness");
    assert_eq!(adversary.physical_skills.len(), 1);
    assert_eq!(adversary.languages.as_ref().unwrap(), &["Alethi", "Iriali"]);
    assert_eq!(adversary.features[0].name, "Look Out!");
    assert_eq!(adversary.features[0].desc, "Warn nearby allies.");
    assert_eq!(adversary.actions.len(), 1);
}

#[test]
fn test_parse() {
    let text = r#" Random Text
Great Fighter
Tier 2 Rival – Medium Humanoid
   Physical   Cognitive   Spiritual
 str def spd int def wil awa def pre
 1 14* 3 0 11 1 3 16 3

Health: 18 (19–36) Focus: 2 Investiture: 3

Movement: 42 ft.
Senses: 21 ft. (sight)
Immunities: vital damage, Stunned
Physical Skills: Walking +4, Heavy Stabbing +3, 
Light Stabbing +4*
Cognitive Skills: Standing +3, Remembering +2, Repairing +2
Spiritual Skills: Seeing +5, Commanding +5, Recognizing +4
Languages: every

features

Tennis player. Gains an advantage on hitting projectiles.

actions

▶ Strike: Racket. Attack +4, reach 5 ft., one target.
Graze: 3 (1d6) blunt damage. Hit: 7 (1d6 + 4) blunt damage.

opportunities and complications

The following options are available when an enemy gains 
an Opportunity or Complication during a scene with the 
Great Fighter:

Opportunity. An enemy can spend #OPPORTUNITY# to prevent the Great
Fighter from being a great fighter, 
until the end of the Great Fighter’s next turn.
Complication. The GM can spend #COMPLICATION# from an enemy’s test to 
have the Great Fighter use their Strike as ↩, 
without spending Focus to do so.

ASdhluadlbasd
    "#;
    assert_debug_snapshot!(parse_page(text), @r#"
    [
        Beast {
            name: "Great Fighter",
            tier: Some(
                2,
            ),
            role: Rival,
            size: Some(
                "Medium",
            ),
            kind: "Humanoid",
            attributes: Attributes {
                strength: "1",
                speed: "3",
                intellect: "0",
                willpower: "1",
                awareness: "3",
                presence: "3",
            },
            defenses: Defenses {
                physical: "14*",
                cognitive: "11",
                spiritual: "16",
            },
            health: Ranged {
                value: 18,
                min: 19,
                max: 36,
            },
            focus: 2,
            investiture: 3,
            deflect: None,
            movement: Movement {
                value: 42,
                extra: [],
                desc: None,
            },
            senses: DescValue {
                value: 21,
                desc: "sight",
            },
            immunities: [
                "vital damage",
                "Stunned",
            ],
            physical_skills: [
                Skill {
                    name: "Walking",
                    value: "4",
                },
                Skill {
                    name: "Heavy Stabbing",
                    value: "3",
                },
                Skill {
                    name: "Light Stabbing",
                    value: "4*",
                },
            ],
            cognitive_skills: [
                Skill {
                    name: "Standing",
                    value: "3",
                },
                Skill {
                    name: "Remembering",
                    value: "2",
                },
                Skill {
                    name: "Repairing",
                    value: "2",
                },
            ],
            spiritual_skills: [
                Skill {
                    name: "Seeing",
                    value: "5",
                },
                Skill {
                    name: "Commanding",
                    value: "5",
                },
                Skill {
                    name: "Recognizing",
                    value: "4",
                },
            ],
            invested_skills: [],
            languages: Some(
                [
                    "every",
                ],
            ),
            features: [
                Feature {
                    name: "Tennis player",
                    desc: "Gains an advantage on hitting projectiles.",
                },
            ],
            actions: [
                Action {
                    activation: One,
                    name: "Strike: Racket",
                    desc: "Attack +4, reach 5 ft., one target.\nGraze: 3 (1d6) blunt damage. Hit: 7 (1d6 + 4) blunt damage.",
                },
            ],
            action_sections: [],
            opportunity: Some(
                "An enemy can spend #OPPORTUNITY# to prevent the Great\nFighter from being a great fighter, \nuntil the end of the Great Fighter’s next turn.",
            ),
            complication: Some(
                "The GM can spend #COMPLICATION# from an enemy’s test to \nhave the Great Fighter use their Strike as ↩, \nwithout spending Focus to do so.",
            ),
        },
    ]
    "#)
}

#[test]
fn conditional_stats_and_invested_skills_preserve_actions() {
    let text = "Runner
Tier 2 Rival – Medium Humanoid
Physical Cognitive Spiritual
str def spd int def wil awa def pre
2 15 3 1 13 2 2 13 1

Health: 30 (24–36) Focus: 3 Investiture: 5
Deflect: 0, unless protected
Movement: 25 ft. while alert
Senses: 10 ft . (sight)
Metallic Art Skills: Allomancy +5 (2 ranks; Iron), Feru-
chemy +4 (2 ranks; Steel)
Surge Skills: Gravitation +6 (3 ranks)
Invested Skills: Adhesion +3

features

Ready. Gain an advantage.

actions

▶ Burn Metal. Gain a benefit.
▶ Swift Step! (Costs 1–2 Investiture) Move 5 feet.

opportunities and complications

Opportunity. An enemy can spend  to gain focus.
Complication. The GM can spend  from an enemy’s test to end the effect.";
    let entries = parse_page(text);
    assert_eq!(entries.len(), 1);
    let runner = &entries[0];
    assert_eq!(runner.deflect.as_ref().unwrap().desc, ", unless protected");
    assert_eq!(runner.movement.desc.as_deref(), Some("while alert"));
    assert_eq!(runner.invested_skills.len(), 4);
    assert_eq!(runner.invested_skills[2].name, "Gravitation");
    assert_eq!(runner.invested_skills[3].name, "Adhesion");
    assert!(runner.to_yaml().contains("invested_skills:"));
    assert!(!runner.to_yaml().contains("surge_skills:"));
    assert!(!runner.to_yaml().contains("metallic_art_skills:"));
    assert_eq!(runner.invested_skills[1].name, "Feruchemy");
    assert_eq!(runner.features.len(), 1);
    assert_eq!(runner.actions.len(), 2);
    assert_eq!(
        runner.actions[1].name,
        "Swift Step! (Costs 1–2 Investiture)"
    );
    assert!(
        runner
            .opportunity
            .as_ref()
            .unwrap()
            .contains("#OPPORTUNITY#")
    );
    assert!(
        runner
            .complication
            .as_ref()
            .unwrap()
            .contains("#COMPLICATION#")
    );
}
