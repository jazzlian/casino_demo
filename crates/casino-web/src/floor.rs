//! 카지노 플로어 배치도. 테이블, 머신, 카메라의 좌표를 DB 에서 읽어 서버에서 SVG 로 그린다.
//!
//! 자리 좌표는 미터가 아니라 배치용 눈금이다. 같은 그림을 플로어 화면과 서베일런스 화면이 함께 쓴다.

use anyhow::Result;
use deadpool_postgres::GenericClient;

use crate::db::all;
use crate::row_struct;

row_struct! {
    pub struct Unit {
        /// table, machine, kiosk
        pub kind: String,
        pub id: i32,
        pub no: String,
        pub name: String,
        pub x: f64,
        pub y: f64,
        pub vip: bool,
        /// busy 오늘 게임이 있었음, idle 비어 있음, closed 칩스 마감 또는 휴장
        pub state: String,
        pub watched: i64,
    }
}

row_struct! {
    pub struct Camera {
        pub id: i32,
        pub no: String,
        pub place: String,
        pub x: f64,
        pub y: f64,
        pub up: bool,
    }
}

row_struct! {
    pub struct Sight {
        pub camera_id: i32,
        pub kind: String,
        pub unit_id: i32,
    }
}

pub struct Plan {
    pub units: Vec<Unit>,
    pub cameras: Vec<Camera>,
    pub sights: Vec<Sight>,
}

pub async fn load(c: &impl GenericClient, property: &str) -> Result<Plan> {
    Ok(Plan {
        units: all(
            c,
            "SELECT 'table' AS kind, t.table_id AS id, t.table_no AS no, g.game_name AS name, t.floor_x::float8 AS x, t.floor_y::float8 AS y, t.zone_code = '02' AS vip, \
                    CASE WHEN COALESCE(d.day_status, '01') <> '01' OR t.table_status <> '01' THEN 'closed' WHEN d.rated_drop > 0 OR EXISTS (SELECT 1 FROM casino.play_session s WHERE s.table_id = t.table_id AND s.business_date = common.fn_business_date()) THEN 'busy' ELSE 'idle' END AS state, \
                    (SELECT count(*) FROM surveillance.camera_target x JOIN surveillance.camera k USING (camera_id) WHERE x.table_id = t.table_id AND k.camera_status = '01') AS watched \
               FROM casino.gaming_table t JOIN casino.game g USING (game_code) LEFT JOIN casino.table_day d ON d.table_id = t.table_id AND d.business_date = common.fn_business_date() WHERE t.property_code = $1 AND t.table_status <> '03' \
             UNION ALL \
             SELECT 'machine', m.machine_id, m.machine_no, m.model_name, m.floor_x::float8, m.floor_y::float8, false, \
                    CASE WHEN m.machine_status <> '01' THEN 'closed' WHEN EXISTS (SELECT 1 FROM casino.play_session s WHERE s.machine_id = m.machine_id AND s.business_date = common.fn_business_date()) THEN 'busy' ELSE 'idle' END, \
                    (SELECT count(*) FROM surveillance.camera_target x JOIN surveillance.camera k USING (camera_id) WHERE x.machine_id = m.machine_id AND k.camera_status = '01') \
               FROM casino.gaming_machine m WHERE m.property_code = $1 AND m.machine_status <> '03' \
             UNION ALL SELECT 'kiosk', kiosk_id, kiosk_no, '무인교환기', floor_x::float8, floor_y::float8, false, 'idle', 1 FROM tito.kiosk WHERE property_code = $1 ORDER BY 1, 2",
            &[&property],
        )
        .await?,
        cameras: all(
            c,
            "SELECT camera_id AS id, camera_no AS no, location_name AS place, floor_x::float8 AS x, floor_y::float8 AS y, camera_status = '01' AS up FROM surveillance.camera WHERE property_code = $1 AND floor_x IS NOT NULL ORDER BY camera_id",
            &[&property],
        )
        .await?,
        sights: all(
            c,
            "SELECT t.camera_id, CASE WHEN t.table_id IS NOT NULL THEN 'table' ELSE 'machine' END AS kind, COALESCE(t.table_id, t.machine_id) AS unit_id FROM surveillance.camera_target t JOIN surveillance.camera c USING (camera_id) WHERE c.property_code = $1",
            &[&property],
        )
        .await?,
    })
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `watch` 가 참이면 카메라와 시야를 겹쳐 그리고, 비추는 카메라가 없는 자리를 붉게 표시한다
pub fn draw(plan: &Plan, watch: bool) -> String {
    let right = plan.units.iter().map(|u| u.x).chain(plan.cameras.iter().map(|c| c.x)).fold(40.0, f64::max) + 8.0;
    let bottom = plan.units.iter().map(|u| u.y).fold(20.0, f64::max) + 7.0;
    let mut svg =
        format!("<svg class=\"floor\" viewBox=\"0 -4 {right:.1} {:.1}\" role=\"img\" aria-label=\"카지노 플로어 배치도\">", bottom + 4.0);
    let vip: Vec<&Unit> = plan.units.iter().filter(|u| u.vip).collect();
    if let (Some(x0), Some(x1), Some(y1)) =
        (vip.iter().map(|u| u.x).reduce(f64::min), vip.iter().map(|u| u.x).reduce(f64::max), vip.iter().map(|u| u.y).reduce(f64::max))
    {
        svg += &format!(
            "<rect class=\"area\" x=\"{:.1}\" y=\"3.6\" width=\"{:.1}\" height=\"{:.1}\" rx=\"1\"/><text class=\"area-name\" x=\"{:.1}\" y=\"5.6\">VIP 룸</text>",
            x0 - 5.5,
            x1 - x0 + 11.0,
            y1 + 1.0,
            x0 - 5.0
        );
    }
    svg += "<rect class=\"area\" x=\"1\" y=\"-3\" width=\"11\" height=\"5.4\" rx=\".5\"/><text class=\"area-name\" x=\"1.8\" y=\"-1\">케이지</text>";
    if watch {
        for s in &plan.sights {
            let (Some(c), Some(u)) =
                (plan.cameras.iter().find(|c| c.id == s.camera_id), plan.units.iter().find(|u| u.kind == s.kind && u.id == s.unit_id))
            else {
                continue;
            };
            svg += &format!(
                "<line class=\"sight{}\" x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\"/>",
                if c.up { "" } else { " down" },
                c.x,
                c.y,
                u.x,
                u.y
            );
        }
    }
    for u in &plan.units {
        let state = if watch && u.watched == 0 {
            "alarm"
        } else if watch {
            ""
        } else {
            &u.state
        };
        let title = format!("{} {}{}", u.no, u.name, if u.watched == 0 { ", 비추는 카메라 없음" } else { "" });
        let shape = match u.kind.as_str() {
            // 바카라 테이블처럼 딜러 쪽이 곧고 손님 쪽이 둥근 모양
            "table" => format!(
                "<path class=\"unit {state}\" d=\"M{0:.1} {1:.1}h7.6v1.4a3.8 2.8 0 0 1 -7.6 0z\"/><text x=\"{2:.1}\" y=\"{3:.1}\">{4}</text>",
                u.x - 3.8,
                u.y - 2.0,
                u.x,
                u.y + 0.2,
                escape(&u.no)
            ),
            "machine" => format!(
                "<rect class=\"unit {state}\" x=\"{:.1}\" y=\"{:.1}\" width=\"3.6\" height=\"3.2\" rx=\".4\"/><text class=\"sub\" x=\"{:.1}\" y=\"{:.1}\">{}</text>",
                u.x - 1.8,
                u.y - 1.6,
                u.x,
                u.y + 0.5,
                escape(&u.no)
            ),
            _ => format!(
                "<rect class=\"unit\" x=\"{:.1}\" y=\"{:.1}\" width=\"4.4\" height=\"2.4\"/><text class=\"sub\" x=\"{:.1}\" y=\"{:.1}\">교환기</text>",
                u.x - 2.2,
                u.y - 1.2,
                u.x,
                u.y + 0.5
            ),
        };
        let body = format!("<title>{}</title>{shape}", escape(&title));
        svg += &match u.kind.as_str() {
            "table" if !watch => format!("<a href=\"/staff/tables/{}\">{body}</a>", u.id),
            _ => format!("<g>{body}</g>"),
        };
    }
    if watch {
        for c in &plan.cameras {
            svg += &format!(
                "<a href=\"/staff/surveillance/cameras/{0}\"><title>{1} {2}{3}</title><path class=\"cam{4}\" d=\"M{5:.1} {6:.1}l1 1.7h-2z\"/></a>",
                c.id,
                escape(&c.no),
                escape(&c.place),
                if c.up { "" } else { ", 장애" },
                if c.up { "" } else { " down" },
                c.x,
                c.y - 0.9
            );
        }
    }
    svg + "</svg>"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unwatched_seats_stand_out() {
        let unit = |id, watched| Unit {
            kind: "table".into(),
            id,
            no: format!("B<{id}"),
            name: "바카라".into(),
            x: 10.0,
            y: 8.0,
            vip: false,
            state: "busy".into(),
            watched,
        };
        let plan = Plan {
            units: vec![unit(1, 1), unit(2, 0)],
            cameras: vec![Camera { id: 9, no: "C1".into(), place: "x".into(), x: 1.0, y: 1.0, up: false }],
            sights: vec![Sight { camera_id: 9, kind: "table".into(), unit_id: 1 }],
        };
        let watch = draw(&plan, true);
        assert_eq!((watch.matches("unit alarm").count(), watch.matches("sight down").count()), (1, 1));
        assert!(!watch.contains("B<1") && watch.contains("B&lt;1"));
        assert!(!draw(&plan, false).contains("alarm") && draw(&plan, false).contains("/staff/tables/1"));
    }
}
