use std::collections::{BTreeSet, HashMap};

use serde_json::{Map, Value};

use super::action_event_type;
use crate::{
    builder::model::{tile_index, track_range},
    chart::Chart,
};

pub(super) struct RelatedAction<'a> {
    pub index: usize,
    pub floor: usize,
    pub event_type: &'a str,
    pub action: &'a Map<String, Value>,
}

pub(super) fn collect_related_actions(chart: &Chart, target: usize) -> Vec<RelatedAction<'_>> {
    const APPEARANCE_FIELDS: &[&str] = &[
        "track_color",
        "track_animation",
        "track_disappear_animation",
        "beats_ahead",
        "beats_behind",
    ];
    const POSITION_FIELDS: &[&str] = &["rotation", "scale", "opacity", "stick_to_floors"];

    let Some(actions) = chart.source["actions"].as_array() else {
        return Vec::new();
    };
    // 编译轨道还包含最后一个出段的落点，End 以该落点为准。
    let last = chart.steps.len();
    let mut related = BTreeSet::new();
    let mut inherited = HashMap::new();
    let mut offsets = Vec::new();
    let mut last_position_anchor = None;

    for (index, action) in actions.iter().enumerate() {
        let Some(map) = action.as_object() else {
            continue;
        };
        let Some(floor) = action["floor"].as_u64().map(|value| value as usize) else {
            continue;
        };
        if floor > last || action["active"].as_bool() == Some(false) {
            continue;
        }
        let event_type = action_event_type(map);
        let source = (floor, index);
        let inherited_on_target = floor <= target
            && (floor == target || action["just_this_tile"].as_bool() != Some(true));
        match event_type {
            "MoveTrack" | "LightBridge" | "CollectTrack" if floor != target => {
                let affects_target =
                    track_range(action, floor, last).is_ok_and(|(range, stride)| {
                        range.contains(&target) && (target - range.start()).is_multiple_of(stride)
                    });
                let collects_to_target = event_type == "CollectTrack"
                    && tile_index(&action["target_tile"], floor, last) == Ok(target);
                if affects_target || collects_to_target {
                    related.insert(source);
                }
            }
            "Checkpoint" if floor != target => {
                let offset = action
                    .get("tile_offset")
                    .or_else(|| action.get("tileOffset"))
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                if let Some(start) = floor.checked_add_signed(offset as isize)
                    && let Some(steps) = chart.steps.get(start..)
                    && (start == target
                        || steps
                            .iter()
                            .position(|step| !step.midspin)
                            .is_some_and(|index| start + index == target))
                {
                    related.insert(source);
                }
            }
            "PositionTrack" if action["editor_only"].as_bool() != Some(true) => {
                if action.get("position_offset").is_some() {
                    let reference =
                        tile_index(&action["relative_to"], floor, last).unwrap_or(floor);
                    if floor != target && reference == target {
                        related.insert(source);
                    }
                    if inherited_on_target {
                        offsets.push(source);
                        if reference != floor {
                            last_position_anchor = last_position_anchor.max(Some(source));
                        }
                    }
                }
                if inherited_on_target {
                    for &field in POSITION_FIELDS {
                        if action.get(field).is_some() {
                            let entry = inherited.entry(field).or_insert(source);
                            *entry = (*entry).max(source);
                        }
                    }
                }
            }
            "ColorTrack" | "AnimateTrack" | "ChangeTrack" if inherited_on_target => {
                for &field in APPEARANCE_FIELDS {
                    if action.get(field).is_some() {
                        let entry = inherited.entry(field).or_insert(source);
                        *entry = (*entry).max(source);
                    }
                }
            }
            _ => {}
        }
    }

    related.extend(inherited.into_values().filter(|source| source.0 != target));
    related.extend(offsets.into_iter().filter(|source| {
        source.0 != target && last_position_anchor.is_none_or(|anchor| *source >= anchor)
    }));
    related
        .into_iter()
        .filter_map(|(floor, index)| {
            let action = actions[index].as_object()?;
            Some(RelatedAction {
                index,
                floor,
                event_type: action_event_type(action),
                action,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::collect_related_actions;
    use crate::chart::{Chart, ChartGeometry, Step};

    fn test_chart(source: serde_json::Value) -> Chart {
        let steps = (0..8)
            .map(|floor| Step {
                center: [floor as f32, 0.0],
                direction: 0.0,
                heading: 180.0,
                midspin: floor == 3,
                time: floor as f64,
                end: (floor + 1) as f64,
                kind: String::new(),
                count_in_length: 0.0,
                opening_origin: None,
            })
            .collect();
        Chart::from_source(
            source,
            None,
            ChartGeometry {
                steps,
                end_center: [8.0, 0.0],
            },
        )
    }

    #[test]
    fn resolves_ranges_target_references_and_midspin_checkpoints() {
        let chart = test_chart(json!({
            "actions": [
                {"floor":1,"event_type":"MoveTrack","start_tile":[-2,"End"],"end_tile":[2,"Start"],"gap_length":1},
                {"floor":5,"event_type":"CollectTrack","target_tile":[-1,"ThisTile"]},
                {"floor":2,"event_type":"LightBridge","start_tile":[0,"Start"],"end_tile":[0,"End"],"active":false},
                {"floor":1,"event_type":"Checkpoint","tile_offset":2},
                {"floor":4,"event_type":"MoveTrack"},
                {"floor":6,"event_type":"PositionTrack","position_offset":[1,0],"relative_to":[4,"Start"]},
                {"floor":2,"event_type":"LightBridge","start_tile":[-8,"Start"],"end_tile":[99,"End"],"gap_length":6}
            ]
        }));
        let result: Vec<_> = collect_related_actions(&chart, 4)
            .into_iter()
            .map(|event| (event.index, event.floor))
            .collect();
        assert_eq!(result, [(0, 1), (3, 1), (1, 5), (5, 6)]);

        let indices: Vec<_> = collect_related_actions(&chart, 3)
            .into_iter()
            .map(|event| event.index)
            .collect();
        assert_eq!(indices, [3]);
        assert!(
            collect_related_actions(&chart, 7)
                .iter()
                .any(|event| event.index == 6)
        );
    }

    #[test]
    fn shows_active_inherited_fields_and_deduplicates_anchored_events() {
        let chart = test_chart(json!({
            "actions": [
                {"floor":3,"event_type":"ChangeTrack","track_color":"abcdef","beats_ahead":2},
                {"floor":1,"event_type":"ColorTrack","track_color":"aaaaaa"},
                {"floor":0,"event_type":"AnimateTrack","track_animation":"Fade","beats_ahead":3},
                {"floor":2,"event_type":"ColorTrack","track_color":"bbbbbb","just_this_tile":true},
                {"floor":1,"event_type":"PositionTrack","position_offset":[1,0]},
                {"floor":2,"event_type":"PositionTrack","position_offset":[0,1],"relative_to":[4,"Start"],"rotation":10},
                {"floor":3,"event_type":"PositionTrack","position_offset":[0,1]},
                {"floor":4,"event_type":"PositionTrack","rotation":20,"just_this_tile":true},
                {"floor":2,"event_type":"PositionTrack","opacity":0,"editor_only":true}
            ]
        }));
        let result: Vec<_> = collect_related_actions(&chart, 4)
            .into_iter()
            .map(|event| event.index)
            .collect();
        assert_eq!(result, [2, 5, 0, 6]);
    }
}
