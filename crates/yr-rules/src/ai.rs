//! Typed task forces, scripts, teams and triggers from `aimd.ini`.
//!
//! Script action numbers and trigger columns stay verbatim. The retail file
//! records them and does not define the orders they cause. A member count is
//! stored as a number on one slot. It is never used as an allocation size.

use std::collections::{BTreeMap, HashMap};

use yr_formats::{IniFile, IniSection};

use crate::{issue, type_list, Decimal, Issue, Registry, Severity};

/// One `count,Type` line in a task force. `index` is the numbered key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskForceMember {
    pub index: u32,
    pub count: i64,
    pub kind: String,
}

/// A `[TaskForces]` entry. `defined` is false when the list names an ID
/// that has no section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskForce {
    pub id: String,
    /// Position in `[TaskForces]`.
    pub index: usize,
    pub defined: bool,
    pub name: Option<String>,
    pub group: Option<i64>,
    pub members: Vec<TaskForceMember>,
}

/// One `action,argument` line. Both numbers are the file's integers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptStep {
    pub index: u32,
    pub action: i64,
    pub argument: i64,
}

/// A `[ScriptTypes]` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptType {
    pub id: String,
    /// Position in `[ScriptTypes]`.
    pub index: usize,
    pub defined: bool,
    pub name: Option<String>,
    pub steps: Vec<ScriptStep>,
}

/// A `[TeamTypes]` entry. Boolean and integer keys are copied from the
/// section. Missing keys stay `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamType {
    pub id: String,
    /// Position in `[TeamTypes]`.
    pub index: usize,
    pub defined: bool,
    pub name: Option<String>,
    pub veteran_level: Option<i64>,
    pub mind_control_decision: Option<i64>,
    pub loadable: Option<bool>,
    pub full: Option<bool>,
    pub annoyance: Option<bool>,
    pub guard_slower: Option<bool>,
    pub house: Option<String>,
    pub recruiter: Option<bool>,
    pub autocreate: Option<bool>,
    pub prebuild: Option<bool>,
    pub reinforce: Option<bool>,
    pub droppod: Option<bool>,
    pub use_transport_origin: Option<bool>,
    pub whiner: Option<bool>,
    pub loose_recruit: Option<bool>,
    pub aggressive: Option<bool>,
    pub suicide: Option<bool>,
    pub priority: Option<i64>,
    pub max: Option<i64>,
    pub tech_level: Option<i64>,
    pub group: Option<i64>,
    pub on_trans_only: Option<bool>,
    pub avoid_threats: Option<bool>,
    pub ion_immune: Option<bool>,
    pub transports_return_on_unload: Option<bool>,
    pub are_team_members_recruitable: Option<bool>,
    pub is_base_defense: Option<bool>,
    pub only_target_house_enemy: Option<bool>,
    pub script: Option<String>,
    pub task_force: Option<String>,
}

/// One `[AITriggerTypes]` row.
///
/// `fields` holds every comma column after the team id, trimmed, in file
/// order. The three weight columns are also parsed. The other columns stay
/// unnamed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiTrigger {
    pub id: String,
    /// Position in `[AITriggerTypes]`.
    pub index: usize,
    pub name: String,
    pub team: String,
    pub fields: Vec<String>,
    /// Starting weight. Column after the comparator. Retail Bombard uses 50.
    pub starting_weight: Option<Decimal>,
    /// Minimum weight. Retail Bombard uses 10.
    pub minimum_weight: Option<Decimal>,
    /// Maximum weight. Retail Bombard uses 50.
    pub maximum_weight: Option<Decimal>,
}

/// Typed `aimd.ini`.
#[derive(Debug, Clone, Default)]
pub struct AiData {
    pub task_forces: Registry<TaskForce>,
    pub scripts: Registry<ScriptType>,
    pub teams: Registry<TeamType>,
    pub triggers: Registry<AiTrigger>,
    pub issues: Vec<Issue>,
}

const TEAM_KEYS: &[&str] = &[
    "Name",
    "VeteranLevel",
    "MindControlDecision",
    "Loadable",
    "Full",
    "Annoyance",
    "GuardSlower",
    "House",
    "Recruiter",
    "Autocreate",
    "Prebuild",
    "Reinforce",
    "Droppod",
    "UseTransportOrigin",
    "Whiner",
    "LooseRecruit",
    "Aggressive",
    "Suicide",
    "Priority",
    "Max",
    "TechLevel",
    "Group",
    "OnTransOnly",
    "AvoidThreats",
    "IonImmune",
    "TransportsReturnOnUnload",
    "AreTeamMembersRecruitable",
    "IsBaseDefense",
    "OnlyTargetHouseEnemy",
    "Script",
    "TaskForce",
];

impl AiData {
    pub fn load(ini: &IniFile) -> Self {
        let mut out = Self::default();
        load_listed(
            ini,
            "TaskForces",
            &mut out.task_forces,
            &mut out.issues,
            load_task_force,
        );
        load_listed(
            ini,
            "ScriptTypes",
            &mut out.scripts,
            &mut out.issues,
            load_script,
        );
        load_listed(ini, "TeamTypes", &mut out.teams, &mut out.issues, load_team);
        load_triggers(ini, &mut out);
        warn_dangling(&out.teams, &out.scripts, &out.task_forces, &mut out.issues);
        warn_trigger_teams(&out.triggers, &out.teams, &mut out.issues);
        out
    }
}

fn load_listed<T>(
    ini: &IniFile,
    section: &str,
    registry: &mut Registry<T>,
    issues: &mut Vec<Issue>,
    load: fn(&IniFile, &str, usize, &mut Vec<Issue>) -> T,
) {
    for (index, id) in type_list(ini, section, issues).into_iter().enumerate() {
        let item = load(ini, &id, index, issues);
        if !registry.insert(&id, item) {
            issues.push(issue(
                Severity::Note,
                section,
                format!("{id} listed twice; first kept"),
            ));
        }
    }
}

fn load_task_force(ini: &IniFile, id: &str, index: usize, issues: &mut Vec<Issue>) -> TaskForce {
    let Some(sec) = ini.section(id) else {
        issues.push(issue(
            Severity::Note,
            id,
            "listed in [TaskForces] but has no section".into(),
        ));
        return TaskForce {
            id: id.to_string(),
            index,
            defined: false,
            name: None,
            group: None,
            members: Vec::new(),
        };
    };
    note_reused_keys(sec, id, issues);
    let members = numbered_slots(sec, id, issues)
        .into_iter()
        .filter_map(|(slot, text)| match parse_member(&text) {
            Some((count, kind)) => Some(TaskForceMember {
                index: slot,
                count,
                kind,
            }),
            None => {
                issues.push(issue(
                    Severity::Warning,
                    id,
                    format!("task force slot {slot}={text} is not count,type"),
                ));
                None
            }
        })
        .collect();
    TaskForce {
        id: id.to_string(),
        index,
        defined: true,
        name: text_key(sec, "Name", id, issues),
        group: integer_key(sec, "Group", id, issues),
        members,
    }
}

fn load_script(ini: &IniFile, id: &str, index: usize, issues: &mut Vec<Issue>) -> ScriptType {
    let Some(sec) = ini.section(id) else {
        issues.push(issue(
            Severity::Note,
            id,
            "listed in [ScriptTypes] but has no section".into(),
        ));
        return ScriptType {
            id: id.to_string(),
            index,
            defined: false,
            name: None,
            steps: Vec::new(),
        };
    };
    note_reused_keys(sec, id, issues);
    let steps = numbered_slots(sec, id, issues)
        .into_iter()
        .filter_map(|(slot, text)| match parse_step(&text) {
            Some((action, argument)) => Some(ScriptStep {
                index: slot,
                action,
                argument,
            }),
            None => {
                issues.push(issue(
                    Severity::Warning,
                    id,
                    format!("script slot {slot}={text} is not action,argument"),
                ));
                None
            }
        })
        .collect();
    ScriptType {
        id: id.to_string(),
        index,
        defined: true,
        name: text_key(sec, "Name", id, issues),
        steps,
    }
}

fn load_team(ini: &IniFile, id: &str, index: usize, issues: &mut Vec<Issue>) -> TeamType {
    let Some(sec) = ini.section(id) else {
        issues.push(issue(
            Severity::Note,
            id,
            "listed in [TeamTypes] but has no section".into(),
        ));
        return empty_team(id, index);
    };
    note_reused_keys(sec, id, issues);
    for (key, _) in &sec.entries {
        if !TEAM_KEYS
            .iter()
            .any(|known| known.eq_ignore_ascii_case(key))
        {
            issues.push(issue(Severity::Note, id, format!("unread team key {key}")));
        }
    }
    TeamType {
        id: id.to_string(),
        index,
        defined: true,
        name: text_key(sec, "Name", id, issues),
        veteran_level: integer_key(sec, "VeteranLevel", id, issues),
        mind_control_decision: integer_key(sec, "MindControlDecision", id, issues),
        loadable: bool_key(sec, "Loadable", id, issues),
        full: bool_key(sec, "Full", id, issues),
        annoyance: bool_key(sec, "Annoyance", id, issues),
        guard_slower: bool_key(sec, "GuardSlower", id, issues),
        house: text_key(sec, "House", id, issues),
        recruiter: bool_key(sec, "Recruiter", id, issues),
        autocreate: bool_key(sec, "Autocreate", id, issues),
        prebuild: bool_key(sec, "Prebuild", id, issues),
        reinforce: bool_key(sec, "Reinforce", id, issues),
        droppod: bool_key(sec, "Droppod", id, issues),
        use_transport_origin: bool_key(sec, "UseTransportOrigin", id, issues),
        whiner: bool_key(sec, "Whiner", id, issues),
        loose_recruit: bool_key(sec, "LooseRecruit", id, issues),
        aggressive: bool_key(sec, "Aggressive", id, issues),
        suicide: bool_key(sec, "Suicide", id, issues),
        priority: integer_key(sec, "Priority", id, issues),
        max: integer_key(sec, "Max", id, issues),
        tech_level: integer_key(sec, "TechLevel", id, issues),
        group: integer_key(sec, "Group", id, issues),
        on_trans_only: bool_key(sec, "OnTransOnly", id, issues),
        avoid_threats: bool_key(sec, "AvoidThreats", id, issues),
        ion_immune: bool_key(sec, "IonImmune", id, issues),
        transports_return_on_unload: bool_key(sec, "TransportsReturnOnUnload", id, issues),
        are_team_members_recruitable: bool_key(sec, "AreTeamMembersRecruitable", id, issues),
        is_base_defense: bool_key(sec, "IsBaseDefense", id, issues),
        only_target_house_enemy: bool_key(sec, "OnlyTargetHouseEnemy", id, issues),
        script: text_key(sec, "Script", id, issues),
        task_force: text_key(sec, "TaskForce", id, issues),
    }
}

fn empty_team(id: &str, index: usize) -> TeamType {
    TeamType {
        id: id.to_string(),
        index,
        defined: false,
        name: None,
        veteran_level: None,
        mind_control_decision: None,
        loadable: None,
        full: None,
        annoyance: None,
        guard_slower: None,
        house: None,
        recruiter: None,
        autocreate: None,
        prebuild: None,
        reinforce: None,
        droppod: None,
        use_transport_origin: None,
        whiner: None,
        loose_recruit: None,
        aggressive: None,
        suicide: None,
        priority: None,
        max: None,
        tech_level: None,
        group: None,
        on_trans_only: None,
        avoid_threats: None,
        ion_immune: None,
        transports_return_on_unload: None,
        are_team_members_recruitable: None,
        is_base_defense: None,
        only_target_house_enemy: None,
        script: None,
        task_force: None,
    }
}

/// Weight columns sit after the comparator: starting, minimum, maximum.
/// A missing column stays unset. Text that is not a decimal is a warning
/// and stays unset. It is never an allocation size.
fn weight_column(
    fields: &[String],
    index: usize,
    id: &str,
    label: &str,
    issues: &mut Vec<Issue>,
) -> Option<Decimal> {
    let text = fields.get(index)?;
    match Decimal::parse(text) {
        Some(value) => Some(value),
        None => {
            issues.push(issue(
                Severity::Warning,
                id,
                format!("{label} weight {text} is not a decimal"),
            ));
            None
        }
    }
}

fn load_triggers(ini: &IniFile, out: &mut AiData) {
    let Some(sec) = ini.section("AITriggerTypes") else {
        out.issues.push(issue(
            Severity::Warning,
            "AITriggerTypes",
            "type list missing".into(),
        ));
        return;
    };
    let mut order: Vec<String> = Vec::new();
    let mut values: HashMap<String, (String, String)> = HashMap::new();
    for (key, value) in &sec.entries {
        let folded = key.to_ascii_uppercase();
        if values
            .insert(folded.clone(), (key.clone(), value.trim().to_string()))
            .is_some()
        {
            out.issues.push(issue(
                Severity::Note,
                "AITriggerTypes",
                format!("index {key} reused; last value wins"),
            ));
        } else {
            order.push(folded);
        }
    }
    for (index, folded) in order.into_iter().enumerate() {
        let (id, value) = &values[&folded];
        let columns: Vec<String> = value
            .split(',')
            .map(|part| part.trim().to_string())
            .collect();
        if columns.len() < 2 || columns[0].is_empty() || columns[1].is_empty() {
            out.issues.push(issue(
                Severity::Warning,
                id,
                format!("trigger row needs a name and a team, got {value}"),
            ));
            continue;
        }
        let fields = columns[2..].to_vec();
        let trigger = AiTrigger {
            id: id.clone(),
            index,
            name: columns[0].clone(),
            team: columns[1].clone(),
            starting_weight: weight_column(&fields, 5, id, "starting", &mut out.issues),
            minimum_weight: weight_column(&fields, 6, id, "minimum", &mut out.issues),
            maximum_weight: weight_column(&fields, 7, id, "maximum", &mut out.issues),
            fields,
        };
        let _ = out.triggers.insert(id, trigger);
    }
}

fn warn_dangling(
    teams: &Registry<TeamType>,
    scripts: &Registry<ScriptType>,
    task_forces: &Registry<TaskForce>,
    issues: &mut Vec<Issue>,
) {
    for team in teams.iter() {
        if let Some(script) = &team.script {
            if !scripts.contains(script) {
                issues.push(issue(
                    Severity::Warning,
                    &team.id,
                    format!("script {script} is not registered"),
                ));
            }
        }
        if let Some(task_force) = &team.task_force {
            if !task_forces.contains(task_force) {
                issues.push(issue(
                    Severity::Warning,
                    &team.id,
                    format!("task force {task_force} is not registered"),
                ));
            }
        }
    }
}

fn warn_trigger_teams(
    triggers: &Registry<AiTrigger>,
    teams: &Registry<TeamType>,
    issues: &mut Vec<Issue>,
) {
    for trigger in triggers.iter() {
        if !teams.contains(&trigger.team) {
            issues.push(issue(
                Severity::Warning,
                &trigger.id,
                format!("team {} is not registered", trigger.team),
            ));
        }
    }
}

/// Numbered keys in source order, then sorted by index. The numeric value
/// is the slot. A key that does not fit in `u32` is skipped, so a wide
/// index cannot size a table.
fn numbered_slots(
    sec: &IniSection,
    section: &str,
    issues: &mut Vec<Issue>,
) -> BTreeMap<u32, String> {
    let mut slots = BTreeMap::new();
    for (key, value) in &sec.entries {
        if key.is_empty() || !key.bytes().all(|byte| byte.is_ascii_digit()) {
            continue;
        }
        let Ok(index) = key.parse::<u32>() else {
            issues.push(issue(
                Severity::Warning,
                section,
                format!("slot index {key} does not fit"),
            ));
            continue;
        };
        if slots.insert(index, value.trim().to_string()).is_some() {
            issues.push(issue(
                Severity::Note,
                section,
                format!("index {index} reused; last value wins"),
            ));
        }
    }
    slots
}

/// `count,Type`. The count is one integer. Extra columns, a negative count
/// and a count that does not fit in `i64` are rejected.
fn parse_member(text: &str) -> Option<(i64, String)> {
    let (count, kind) = text.split_once(',')?;
    if kind.contains(',') {
        return None;
    }
    let count: i64 = count.trim().parse().ok()?;
    if count < 0 {
        return None;
    }
    let kind = kind.trim();
    if kind.is_empty() || !kind.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return None;
    }
    Some((count, kind.to_string()))
}

fn parse_step(text: &str) -> Option<(i64, i64)> {
    let (action, argument) = text.split_once(',')?;
    if argument.contains(',') {
        return None;
    }
    Some((action.trim().parse().ok()?, argument.trim().parse().ok()?))
}

fn note_reused_keys(sec: &IniSection, section: &str, issues: &mut Vec<Issue>) {
    let mut seen: Vec<String> = Vec::new();
    for (key, _) in &sec.entries {
        // Numbered slots report their own reuse. This covers Name, Group and team keys.
        if !key.is_empty() && key.bytes().all(|byte| byte.is_ascii_digit()) {
            continue;
        }
        let folded = key.to_ascii_uppercase();
        if seen.iter().any(|existing| existing == &folded) {
            issues.push(issue(
                Severity::Note,
                section,
                format!("key {key} reused; last value wins"),
            ));
        } else {
            seen.push(folded);
        }
    }
}

fn text_key(sec: &IniSection, key: &str, section: &str, issues: &mut Vec<Issue>) -> Option<String> {
    let text = sec.get(key)?.trim();
    if text.is_empty() {
        issues.push(issue(Severity::Warning, section, format!("{key} is empty")));
        None
    } else {
        Some(text.to_string())
    }
}

fn integer_key(sec: &IniSection, key: &str, section: &str, issues: &mut Vec<Issue>) -> Option<i64> {
    let text = sec.get(key)?;
    match text.trim().parse::<i64>() {
        Ok(value) => Some(value),
        Err(_) => {
            issues.push(issue(
                Severity::Warning,
                section,
                format!("{key}={text} is not an integer"),
            ));
            None
        }
    }
}

fn bool_key(sec: &IniSection, key: &str, section: &str, issues: &mut Vec<Issue>) -> Option<bool> {
    let text = sec.get(key)?;
    match sec.get_bool(key) {
        Some(value) => Some(value),
        None => {
            issues.push(issue(
                Severity::Warning,
                section,
                format!("{key}={text} is not a boolean"),
            ));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bombard() -> AiData {
        AiData::load(&IniFile::parse(
            "\
[TaskForces]
0=TF
[ScriptTypes]
0=SCR
[TeamTypes]
0=TEAM
[AITriggerTypes]
TRIG=Allied Bombard - E1,TEAM,<all>,8,1,GATECH,0100,50.000000,10.000000,50.000000,1,0,1,0,<none>,0,0,0
[TF]
Name=2 Prism Tanks
1=2,SREF
0=9,MTNK
Group=-1
[SCR]
Name=General Base Defense Attack
0=54,0
1=53,0
2=0,7
3=49,0
4=0,2
5=0,1
[TEAM]
Name=Allied Bombard - E1
VeteranLevel=1
MindControlDecision=0
Loadable=no
Full=no
Annoyance=no
GuardSlower=yes
House=<none>
Recruiter=no
Autocreate=yes
Prebuild=no
Reinforce=no
Droppod=no
UseTransportOrigin=no
Whiner=yes
LooseRecruit=no
Aggressive=yes
Suicide=no
Priority=5
Max=1
TechLevel=0
Group=-1
OnTransOnly=no
AvoidThreats=yes
IonImmune=no
TransportsReturnOnUnload=no
AreTeamMembersRecruitable=no
IsBaseDefense=no
OnlyTargetHouseEnemy=no
Script=SCR
TaskForce=TF
",
        ))
    }

    #[test]
    fn bombard_keeps_the_prism_count_script_steps_and_trigger_columns() {
        let ai = bombard();
        assert!(
            ai.issues
                .iter()
                .all(|issue| issue.severity != Severity::Warning),
            "{:#?}",
            ai.issues
        );
        let team = ai.teams.get("team").unwrap();
        assert_eq!(team.name.as_deref(), Some("Allied Bombard - E1"));
        assert_eq!(team.task_force.as_deref(), Some("TF"));
        assert_eq!(team.script.as_deref(), Some("SCR"));
        assert_eq!(team.max, Some(1));
        assert_eq!(team.priority, Some(5));
        assert_eq!(team.suicide, Some(false));
        assert_eq!(team.guard_slower, Some(true));
        assert_eq!(team.is_base_defense, Some(false));
        assert_eq!(team.house.as_deref(), Some("<none>"));
        let force = ai.task_forces.get("tf").unwrap();
        assert_eq!(force.name.as_deref(), Some("2 Prism Tanks"));
        assert_eq!(force.group, Some(-1));
        assert_eq!(
            force
                .members
                .iter()
                .map(|member| (member.index, member.count, member.kind.as_str()))
                .collect::<Vec<_>>(),
            vec![(0, 9, "MTNK"), (1, 2, "SREF")]
        );
        let script = ai.scripts.get("scr").unwrap();
        assert_eq!(
            script
                .steps
                .iter()
                .map(|step| (step.action, step.argument))
                .collect::<Vec<_>>(),
            vec![(54, 0), (53, 0), (0, 7), (49, 0), (0, 2), (0, 1)]
        );
        let trigger = ai.triggers.get("trig").unwrap();
        assert_eq!(trigger.team, "TEAM");
        assert_eq!(trigger.fields[0], "<all>");
        assert_eq!(trigger.fields[3], "GATECH");
        assert_eq!(trigger.fields.len(), 16);
        assert_eq!(trigger.starting_weight, Some(Decimal::from_int(50)));
        assert_eq!(trigger.minimum_weight, Some(Decimal::from_int(10)));
        assert_eq!(trigger.maximum_weight, Some(Decimal::from_int(50)));
    }

    #[test]
    fn a_trigger_weight_that_is_not_decimal_stays_unset() {
        let ai = AiData::load(&IniFile::parse(
            "\
[AITriggerTypes]
TRIG=Name,TEAM,<all>,8,1,GATECH,0100,nope,10.000000,wide
SHORT=Name,TEAM
",
        ));
        let trigger = ai.triggers.get("trig").unwrap();
        assert_eq!(trigger.starting_weight, None);
        assert_eq!(trigger.minimum_weight, Some(Decimal::from_int(10)));
        assert_eq!(trigger.maximum_weight, None);
        let short = ai.triggers.get("short").unwrap();
        assert_eq!(short.starting_weight, None);
        assert_eq!(short.minimum_weight, None);
        assert_eq!(short.maximum_weight, None);
        let warnings: Vec<_> = ai
            .issues
            .iter()
            .filter(|issue| issue.severity == Severity::Warning)
            .map(|issue| issue.message.as_str())
            .collect();
        assert!(warnings
            .iter()
            .any(|message| message.contains("starting weight")));
        assert!(warnings
            .iter()
            .any(|message| message.contains("maximum weight")));
        assert!(!warnings
            .iter()
            .any(|message| message.contains("minimum weight")));
    }

    #[test]
    fn hostile_slot_indexes_and_counts_do_not_grow_the_member_list() {
        let ai = AiData::load(&IniFile::parse(
            "\
[TaskForces]
0=TF
[ScriptTypes]
0=SCR
[TeamTypes]
[AITriggerTypes]
[TF]
0=9223372036854775807,E1
1=-1,E1
2=9223372036854775808,E1
3=1,E1,EXTRA
4=1,
999999999999=2,E2
[SCR]
0=54
1=nope,1
2=1,2,3
3=4,5
",
        ));
        let force = ai.task_forces.get("tf").unwrap();
        assert_eq!(force.members.len(), 1);
        assert_eq!(force.members[0].count, i64::MAX);
        assert_eq!(force.members[0].kind, "E1");
        let script = ai.scripts.get("scr").unwrap();
        assert_eq!(script.steps.len(), 1);
        assert_eq!((script.steps[0].action, script.steps[0].argument), (4, 5));
        let warnings: Vec<_> = ai
            .issues
            .iter()
            .filter(|issue| issue.severity == Severity::Warning)
            .map(|issue| issue.message.as_str())
            .collect();
        assert!(warnings
            .iter()
            .any(|message| message.contains("does not fit")));
        assert!(warnings
            .iter()
            .any(|message| message.contains("not count,type")));
        assert!(warnings
            .iter()
            .any(|message| message.contains("not action,argument")));
    }

    #[test]
    fn a_reused_slot_keeps_the_last_value_and_a_missing_section_stays_empty() {
        let ai = AiData::load(&IniFile::parse(
            "\
[TaskForces]
0=MISSING
1=TF
2=TF
[ScriptTypes]
[TeamTypes]
0=TEAM
[AITriggerTypes]
TRIG=OnlyName
[TF]
0=1,E1
0=2,E2
[TEAM]
Name=Lone
Script=GONE
TaskForce=MISSING
Aggressive=maybe
",
        ));
        assert!(ai
            .task_forces
            .get("missing")
            .is_some_and(|force| { !force.defined && force.members.is_empty() }));
        let force = ai.task_forces.get("tf").unwrap();
        assert_eq!(force.members.len(), 1);
        assert_eq!(force.members[0].count, 2);
        assert_eq!(force.members[0].kind, "E2");
        assert_eq!(ai.task_forces.len(), 2);
        assert!(ai.triggers.is_empty());
        let team = ai.teams.get("team").unwrap();
        assert_eq!(team.aggressive, None);
        assert!(ai.issues.iter().any(|issue| {
            issue.severity == Severity::Warning && issue.message.contains("not registered")
        }));
        assert!(ai
            .issues
            .iter()
            .any(|issue| issue.message.contains("listed twice")));
        assert!(ai
            .issues
            .iter()
            .any(|issue| issue.message.contains("reused")));
        assert!(ai
            .issues
            .iter()
            .any(|issue| issue.message.contains("needs a name and a team")));
    }
}
