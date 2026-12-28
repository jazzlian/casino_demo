//! 그림: 객실 창밖 풍경, 시설 운영시간, 멤버십 등급 표시.
//!
//! 사진 대신 지금 시각의 하늘빛으로 그린다. 색은 SVG 속성으로만 넣어 콘텐츠 보안 정책(인라인 스타일 금지)을 지킨다.

use std::fmt::Write;

/// 화면 크기. 모든 풍경이 같은 창틀에 들어간다
const W: f64 = 480.0;
const H: f64 = 320.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Light {
    Day,
    Dusk,
    Night,
}

impl Light {
    fn at(hour: u32) -> Self {
        match hour {
            7..=16 => Light::Day,
            6 | 17..=18 => Light::Dusk,
            _ => Light::Night,
        }
    }
    /// 낮, 해 질 녘, 밤의 색 가운데 하나
    fn pick(self, day: &'static str, dusk: &'static str, night: &'static str) -> &'static str {
        match self {
            Light::Day => day,
            Light::Dusk => dusk,
            Light::Night => night,
        }
    }
    fn name(self) -> &'static str {
        self.pick("day", "dusk", "night")
    }
}

/// 같은 씨앗이면 언제나 같은 값이 나오는 난수. 그림이 새로 고칠 때마다 달라지지 않게 한다
struct Dice(u32);

impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f64::from(self.0 % 10_000) / 10_000.0
    }
    fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.roll()
    }
}

/// SVG 조각을 이어 붙이는 도화지
struct Canvas {
    svg: String,
    light: Light,
    dice: Dice,
}

impl Canvas {
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, fill: &str) {
        _ = write!(self.svg, "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" fill=\"{fill}\"/>");
    }
    fn dot(&mut self, x: f64, y: f64, r: f64, fill: &str) {
        _ = write!(self.svg, "<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"{r:.1}\" fill=\"{fill}\"/>");
    }
    fn oval(&mut self, x: f64, y: f64, rx: f64, ry: f64, fill: &str) {
        _ = write!(self.svg, "<ellipse cx=\"{x:.1}\" cy=\"{y:.1}\" rx=\"{rx:.1}\" ry=\"{ry:.1}\" fill=\"{fill}\"/>");
    }
    fn path(&mut self, d: &str, fill: &str) {
        _ = write!(self.svg, "<path d=\"{d}\" fill=\"{fill}\"/>");
    }
    fn stroke(&mut self, d: &str, color: &str, width: f64) {
        _ = write!(self.svg, "<path d=\"{d}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{width}\" stroke-linecap=\"round\"/>");
    }

    /// 하늘, 해나 달, 별
    fn sky(&mut self, horizon: f64) {
        let l = self.light;
        let (top, mid, low) =
            (l.pick("#8fbcd8", "#3f3a68", "#14122c"), l.pick("#c6dfe9", "#a8627c", "#282450"), l.pick("#f0ead9", "#f2ab78", "#4a4270"));
        let id = l.name();
        _ = write!(
            self.svg,
            "<defs><linearGradient id=\"sky-{id}\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0\" stop-color=\"{top}\"/><stop offset=\".62\" stop-color=\"{mid}\"/><stop offset=\"1\" stop-color=\"{low}\"/></linearGradient></defs>\
             <rect width=\"{W}\" height=\"{horizon:.1}\" fill=\"url(#sky-{id})\"/>"
        );
        match l {
            Light::Day => {
                self.dot(388.0, 62.0, 19.0, "#fff8e4");
                for (x, y, s) in [(70.0, 58.0, 1.0), (210.0, 92.0, 0.7), (322.0, 118.0, 0.55)] {
                    self.cloud(x, y, s, "#ffffff");
                }
            }
            Light::Dusk => {
                self.dot(352.0, horizon - 14.0, 24.0, "#ffe0ae");
                for (x, y, s) in [(96.0, 74.0, 1.0), (236.0, 108.0, 0.8)] {
                    self.cloud(x, y, s, "#d98a86");
                }
            }
            Light::Night => {
                for _ in 0..46 {
                    let (x, y, r) = (self.dice.between(0.0, W), self.dice.between(0.0, horizon * 0.8), self.dice.between(0.4, 1.2));
                    self.dot(x, y, r, "#cfcbe6");
                }
                self.dot(384.0, 60.0, 17.0, "#f6ecc9");
                self.dot(376.0, 55.0, 15.0, "#1b1839");
            }
        }
    }

    /// 아래가 평평한 구름
    fn cloud(&mut self, x: f64, y: f64, s: f64, fill: &str) {
        let d = format!(
            "M{:.1} {y:.1}h{:.1}a{r1:.1} {r1:.1} 0 0 0-{:.1}-{:.1}a{r2:.1} {r2:.1} 0 0 0-{:.1}-{:.1}a{r3:.1} {r3:.1} 0 0 0-{:.1} {:.1}z",
            x,
            92.0 * s,
            13.0 * s,
            15.0 * s,
            47.0 * s,
            10.0 * s,
            32.0 * s,
            25.0 * s,
            r1 = 13.0 * s,
            r2 = 24.0 * s,
            r3 = 15.0 * s
        );
        self.path(&d, fill);
    }

    /// 수평선부터 아래로 이어지는 바다와 물비늘
    fn sea(&mut self, top: f64, bottom: f64) {
        let l = self.light;
        self.rect(0.0, top, W, bottom - top, l.pick("#6fa3b8", "#6a5a80", "#1f2046"));
        self.rect(0.0, top + (bottom - top) * 0.45, W, (bottom - top) * 0.55, l.pick("#4f8aa3", "#54466f", "#191a3b"));
        let glint = l.pick("#d9ecef", "#f7c598", "#8f89b8");
        for i in 0..42 {
            let t = f64::from(i) / 42.0;
            let y = top + 3.0 + (bottom - top - 6.0) * t * t;
            // 해나 달 아래쪽에 물비늘이 모인다
            let center = if l == Light::Dusk { 352.0 } else { 386.0 };
            let x = center + self.dice.between(-1.0, 1.0) * (16.0 + 110.0 * t);
            let w = self.dice.between(5.0, 20.0) * (0.5 + t);
            self.rect(x - w / 2.0, y, w, 1.2 + t, glint);
        }
    }

    /// 창에 불이 켜진 건물
    fn tower(&mut self, x: f64, base: f64, w: f64, h: f64, wall: &str) {
        self.rect(x, base - h, w, h, wall);
        let l = self.light;
        let (lit, dark) = (l.pick("#dfeaf0", "#ffd89a", "#f6d38a"), l.pick("#8ba3b5", "#5b4d73", "#2c2950"));
        let chance = match l {
            Light::Day => 0.35,
            Light::Dusk => 0.45,
            Light::Night => 0.42,
        };
        let cols = ((w - 5.0) / 8.0).floor().max(1.0);
        let gap = (w - cols * 4.6) / (cols + 1.0);
        let mut y = base - h + 6.0;
        while y < base - 7.0 {
            for c in 0..cols as i32 {
                let color = if self.dice.roll() < chance { lit } else { dark };
                self.rect(x + gap + f64::from(c) * (4.6 + gap), y, 4.6, 4.4, color);
            }
            y += 9.0;
        }
    }

    /// 둥근 나무
    fn tree(&mut self, x: f64, base: f64, s: f64, leaf: &str, shade: &str) {
        self.rect(x - 1.6 * s, base - 13.0 * s, 3.2 * s, 13.0 * s, self.light.pick("#6b5646", "#4a3a4c", "#241f3a"));
        self.oval(x, base - 25.0 * s, 13.0 * s, 16.0 * s, shade);
        self.oval(x - 3.0 * s, base - 28.0 * s, 10.0 * s, 12.5 * s, leaf);
    }

    /// 멀리 있는 산줄기
    fn hills(&mut self, base: f64, height: f64, seed: f64, fill: &str) {
        let mut d = format!("M0 {base:.1}");
        for i in 0..=24 {
            let x = W * f64::from(i) / 24.0;
            let t = x / W * std::f64::consts::TAU + seed;
            let y = base - height * (0.5 + 0.26 * (t * 1.3).sin() + 0.18 * (t * 2.7 + 1.0).sin() + 0.06 * (t * 6.1).sin());
            _ = write!(d, "L{x:.1} {y:.1}");
        }
        _ = write!(d, "L{W} {base:.1}z");
        self.path(&d, fill);
    }
}

fn garden(c: &mut Canvas) {
    let l = c.light;
    c.sky(170.0);
    c.hills(172.0, 46.0, 0.4, l.pick("#a9c3bd", "#7d5a78", "#2a2750"));
    c.rect(0.0, 170.0, W, 150.0, l.pick("#8fb07c", "#6b6a5e", "#20304a"));
    let (leaf, shade) = (l.pick("#6f9a6a", "#6d6260", "#26394f"), l.pick("#567f58", "#54495a", "#1c2a42"));
    for i in 0..17 {
        let x = f64::from(i) * 30.0 + c.dice.between(-8.0, 8.0);
        let s = c.dice.between(0.8, 1.25);
        c.tree(x, 180.0, s, leaf, shade);
    }
    // 굽은 산책길과 연못
    let path = l.pick("#e9dfc8", "#c79c84", "#3d3f63");
    c.path("M196 320C206 280 288 268 276 236C268 214 206 212 214 186L224 186C224 208 300 210 306 238C314 272 268 288 276 320z", path);
    c.oval(110.0, 256.0, 74.0, 21.0, l.pick("#5b7f62", "#584d5c", "#1a2740"));
    c.oval(110.0, 254.0, 68.0, 18.0, l.pick("#a9cdd3", "#c98a86", "#3b3f70"));
    c.oval(92.0, 250.0, 26.0, 3.4, l.pick("#d9ecec", "#f1b792", "#5f62a0"));
    for (x, y, s) in [(28.0, 250.0, 1.9), (356.0, 262.0, 2.2), (446.0, 292.0, 2.9)] {
        c.tree(x, y, s, l.pick("#5f8f5e", "#62565c", "#223650"), l.pick("#467349", "#483e54", "#172740"));
    }
    for (x, y) in [(190.0, 232.0), (318.0, 218.0), (300.0, 296.0)] {
        c.rect(x - 0.9, y - 24.0, 1.8, 24.0, l.pick("#6d6a78", "#3f3752", "#5a5680"));
        if l != Light::Day {
            c.dot(x, y - 26.0, 9.0, l.pick("", "#c98a6d", "#4d4862"));
        }
        c.dot(x, y - 26.0, 3.4, l.pick("#fbf6e6", "#ffe3ad", "#fbdf9b"));
    }
}

fn runway(c: &mut Canvas) {
    let l = c.light;
    c.sky(176.0);
    c.rect(0.0, 172.0, W, 10.0, l.pick("#7fb0c2", "#7c6288", "#26285a"));
    c.rect(0.0, 180.0, W, 140.0, l.pick("#a7b08e", "#6f6266", "#23273f"));
    // 관제탑과 낮은 청사
    let wall = l.pick("#dfe4e6", "#8b6f86", "#343162");
    c.path("M34 180V160Q92 142 150 160V180z", wall);
    c.rect(38.0, 165.0, 108.0, 8.0, l.pick("#7f9fb0", "#ffd89a", "#f2cd84"));
    c.path("M168 180L171 120H181L184 180z", wall);
    c.path("M160 120L164 104H188L192 120z", l.pick("#5d7686", "#ffcf8e", "#f6d38a"));
    c.rect(170.0, 98.0, 12.0, 6.0, wall);
    // 활주로: 멀어질수록 좁아진다
    c.path("M288 184H304L470 320H170z", l.pick("#7d7f88", "#4b4259", "#191a30"));
    let mark = l.pick("#f7f6f1", "#e7cdbf", "#aaa7c9");
    for i in 0..7 {
        let t0 = (f64::from(i) + 0.15) / 7.0;
        let t1 = (f64::from(i) + 0.62) / 7.0;
        let at = |t: f64| (296.0 + 24.0 * t * t, 184.0 + 136.0 * t * t, 0.5 + 4.2 * t * t);
        let ((x0, y0, w0), (x1, y1, w1)) = (at(t0), at(t1));
        c.path(&format!("M{:.1} {y0:.1}H{:.1}L{:.1} {y1:.1}H{:.1}z", x0 - w0, x0 + w0, x1 + w1, x1 - w1), mark);
    }
    if l != Light::Day {
        for i in 1..10 {
            let t = (f64::from(i) / 10.0).powi(2);
            for (x0, x1) in [(286.0, 160.0), (306.0, 480.0)] {
                c.dot(x0 + (x1 - x0) * t, 184.0 + 136.0 * t, 0.8 + 2.0 * t, "#ffd27a");
            }
        }
    }
    // 막 떠오른 비행기
    let plane = l.pick("#ffffff", "#f6d9c9", "#d7d3ee");
    c.path("M92 88L176 62Q190 58 196 62Q194 69 182 72L100 97Q92 97 88 92z", plane);
    c.path("M88 93L80 72L88 70L102 88z", l.pick("#7b1f3d", "#7b1f3d", "#a9476a"));
    c.path("M134 78L120 106L130 104L158 72z", l.pick("#c9d2d8", "#c49aa0", "#8f8bb5"));
    c.path("M142 74L128 58L134 56L160 68z", l.pick("#dbe2e6", "#d9b1b0", "#a7a3cb"));
}

fn bridge(c: &mut Canvas) {
    let l = c.light;
    c.sky(176.0);
    c.hills(178.0, 22.0, 2.2, l.pick("#9fb7bd", "#82607f", "#2a2853"));
    c.sea(176.0, 320.0);
    // 바다를 건너는 긴 다리. 주탑 두 개에서 줄을 부챗살처럼 내린다
    let (deck, tower, cable) =
        (l.pick("#5b6b78", "#40375a", "#6a65a0"), l.pick("#eef1f2", "#e9b28d", "#aaa5d6"), l.pick("#dfe8ec", "#c78f86", "#6c67a3"));
    let deck_y = |x: f64| 190.0 - 12.0 * (1.0 - ((x - 180.0) / 300.0).powi(2));
    c.stroke(&format!("M-6 {:.1}Q180 166 486 {:.1}", deck_y(-6.0) + 3.0, deck_y(486.0) + 3.0), deck, 4.0);
    for x in (0..=480).step_by(26) {
        let x = f64::from(x);
        let y = deck_y(x) + 4.0;
        c.rect(x, y, 2.0, (208.0 - y).max(2.0), deck);
    }
    for x in [118.0, 252.0] {
        let base = deck_y(x) + 2.0;
        for k in 1..=7 {
            let k = f64::from(k);
            for side in [-1.0, 1.0] {
                let end = x + side * k * 9.0;
                c.stroke(&format!("M{x} {:.1}L{end:.1} {:.1}", base - 74.0 + k * 4.0, deck_y(end) + 2.0), cable, 0.8);
            }
        }
        c.path(
            &format!(
                "M{:.1} 214L{:.1} {:.1}H{:.1}L{:.1} 214H{:.1}L{x} {:.1}L{:.1} 214z",
                x - 7.0,
                x - 1.6,
                base - 80.0,
                x + 1.6,
                x + 7.0,
                x + 3.6,
                base - 58.0,
                x - 3.6
            ),
            tower,
        );
        if l == Light::Night {
            c.dot(x, base - 82.0, 1.8, "#ff8f7a");
        }
    }
    if l != Light::Day {
        for x in (8..480).step_by(22) {
            c.dot(f64::from(x), deck_y(f64::from(x)) - 1.0, 1.2, "#ffd88c");
        }
    }
    boat(c, 402.0, 246.0, 1.0);
    boat(c, 84.0, 286.0, 1.5);
}

fn boat(c: &mut Canvas, x: f64, y: f64, s: f64) {
    let l = c.light;
    c.path(
        &format!("M{:.1} {y:.1}h{:.1}l-{:.1} {:.1}h-{:.1}z", x - 13.0 * s, 26.0 * s, 4.0 * s, 5.0 * s, 18.0 * s),
        l.pick("#f4f1ea", "#3c3355", "#0f1029"),
    );
    c.path(
        &format!("M{x:.1} {:.1}v-{:.1}l{:.1} {:.1}z", y - 1.5 * s, 20.0 * s, 10.0 * s, 18.0 * s),
        l.pick("#ffffff", "#f3c5a4", "#b7b3dc"),
    );
    c.path(
        &format!("M{:.1} {:.1}v-{:.1}l-{:.1} {:.1}z", x - 1.5 * s, y - 1.5 * s, 15.0 * s, 7.0 * s, 13.5 * s),
        l.pick("#e3dfe8", "#d9a391", "#8d89b8"),
    );
}

fn pool(c: &mut Canvas) {
    let l = c.light;
    c.sky(166.0);
    c.hills(156.0, 34.0, 1.2, l.pick("#a4bfb8", "#7d5876", "#28254e"));
    // 담장과 나무
    let (leaf, shade) = (l.pick("#6b9468", "#665960", "#24364f"), l.pick("#4f7a53", "#4c4158", "#182840"));
    for i in 0..13 {
        let x = f64::from(i) * 40.0 + c.dice.between(-10.0, 10.0);
        let s = c.dice.between(1.1, 1.7);
        c.tree(x, 178.0, s, leaf, shade);
    }
    c.rect(0.0, 164.0, W, 30.0, l.pick("#e6dfd2", "#a07c7c", "#3a3762"));
    c.rect(0.0, 164.0, W, 3.0, l.pick("#f8f4ea", "#cfa090", "#57538a"));
    // 바닥 돌과 수영장
    c.rect(0.0, 194.0, W, 126.0, l.pick("#d9cfbe", "#8d6d74", "#2d2b52"));
    c.path("M96 214H404L470 300H26z", l.pick("#f3eee2", "#b98d86", "#4a4777"));
    c.path("M106 219H394L450 294H46z", l.pick("#66b7c1", "#8f7f9c", "#2f7f92"));
    c.path("M118 226H382L402 252H92z", l.pick("#8fd0d5", "#c08f93", "#46a5b0"));
    let ripple = l.pick("#d5f0f0", "#efc3a7", "#a4e3e2");
    for i in 0..22 {
        let t = f64::from(i) / 22.0;
        let y = 224.0 + 64.0 * t;
        let half = 128.0 + 60.0 * t;
        let x = 250.0 + c.dice.between(-1.0, 1.0) * (half - 34.0);
        let w = c.dice.between(12.0, 34.0) * (0.6 + 0.7 * t);
        c.stroke(&format!("M{:.1} {y:.1}q{:.1} -2.4 {:.1} 0t{:.1} 0", x - w / 2.0, w / 4.0, w / 2.0, w / 2.0), ripple, 1.1);
    }
    // 긴 의자 둘과 파라솔
    let (cloth, frame) = (l.pick("#ffffff", "#f0cbb4", "#bdb8dc"), l.pick("#8a7a66", "#54445a", "#6a6599"));
    for x in [150.0, 226.0] {
        c.path(&format!("M{x} 204l10-13 5 2-7 12h36v4h-44z"), cloth);
        c.rect(x + 3.0, 208.0, 2.0, 7.0, frame);
        c.rect(x + 38.0, 208.0, 2.0, 7.0, frame);
    }
    c.rect(212.4, 150.0, 2.2, 62.0, frame);
    c.path("M168 158Q213 122 258 158z", l.pick("#7b1f3d", "#7b1f3d", "#6b2948"));
    c.path("M198 158Q206 128 213.5 140Q221 128 229 158z", l.pick("#a4506d", "#a4506d", "#8f4766"));
    if l != Light::Day {
        for x in [40.0, 330.0, 440.0] {
            c.dot(x, 200.0, 10.0, l.pick("", "#c28a74", "#4f4a70"));
            c.dot(x, 200.0, 3.2, "#fbdf9b");
        }
    }
}

fn city(c: &mut Canvas) {
    let l = c.light;
    c.sky(230.0);
    c.hills(216.0, 78.0, 3.4, l.pick("#a9bcc0", "#815d7c", "#292652"));
    // 뒤쪽은 옅고 낮게, 앞쪽은 짙고 높게
    let back = l.pick("#b9c5cd", "#8c6c8b", "#322f5e");
    let mut x = -6.0;
    while x < W {
        let (w, h) = (c.dice.between(24.0, 40.0), c.dice.between(48.0, 104.0));
        c.rect(x, 232.0 - h, w, h, back);
        x += w + c.dice.between(2.0, 10.0);
    }
    c.rect(0.0, 228.0, W, 92.0, l.pick("#8d9aa4", "#4d4263", "#1b1a38"));
    let mut x = 6.0;
    for (i, h) in [96.0, 142.0, 74.0, 168.0, 118.0, 88.0, 150.0, 104.0, 70.0].into_iter().enumerate() {
        let w = [42.0, 36.0, 52.0, 38.0, 44.0, 56.0, 36.0, 46.0, 54.0][i];
        let wall = if i % 2 == 0 { l.pick("#e4e8ea", "#6f5877", "#282553") } else { l.pick("#c9d3da", "#5f4c6d", "#211f49") };
        c.tower(x, 262.0, w, h, wall);
        x += w + 9.0;
    }
    // 큰길과 가로수
    c.rect(0.0, 262.0, W, 58.0, l.pick("#7f858d", "#3f3653", "#151530"));
    c.rect(0.0, 262.0, W, 9.0, l.pick("#cfd2d0", "#7f6778", "#2d2b52"));
    for i in 0..12 {
        c.rect(f64::from(i) * 44.0 + 8.0, 297.0, 24.0, 2.4, l.pick("#f1efe6", "#c9a596", "#6d6997"));
    }
    for i in 0..14 {
        c.tree(f64::from(i) * 36.0 + 12.0, 272.0, 0.8, l.pick("#6f9a6a", "#655862", "#243a50"), l.pick("#557f57", "#4c4057", "#1a2b43"));
    }
    if l != Light::Day {
        for (x, y) in [(60.0, 288.0), (148.0, 310.0), (262.0, 287.0), (338.0, 311.0), (430.0, 288.0)] {
            c.rect(x, y, 13.0, 3.0, if y > 300.0 { "#ffe6a8" } else { "#e0665a" });
        }
    }
}

fn beach(c: &mut Canvas) {
    let l = c.light;
    c.sky(168.0);
    c.sea(168.0, 268.0);
    // 오른쪽 곶
    c.path(
        "M300 168Q338 164 360 146Q392 118 430 122Q462 126 486 112V178Q420 176 372 178Q330 176 300 168z",
        l.pick("#7b9c86", "#5f4d68", "#1f2947"),
    );
    c.path("M380 168Q410 140 440 142Q466 144 486 134V178H372z", l.pick("#648a70", "#4d3f5c", "#182139"));
    for (x, h) in [(404.0, 26.0), (424.0, 34.0), (446.0, 22.0)] {
        c.tower(x, 160.0, 15.0, h, l.pick("#e9ebe9", "#77607c", "#2c2a58"));
    }
    // 밀려온 파도와 모래
    let (foam, wet, sand) =
        (l.pick("#f4faf9", "#f1c6a9", "#8d8abb"), l.pick("#cdb894", "#8d6b6d", "#33335c"), l.pick("#ecdcb9", "#bf9281", "#45426d"));
    c.path("M0 262Q90 236 190 250T372 236Q430 230 480 240V320H0z", foam);
    c.path("M0 268Q92 243 190 257T372 243Q430 237 480 247V320H0z", wet);
    c.path("M0 282Q100 256 196 270T376 258Q430 252 480 262V320H0z", sand);
    for (y, x, w) in [(214.0, 60.0, 130.0), (228.0, 210.0, 170.0), (240.0, 20.0, 110.0), (200.0, 260.0, 90.0)] {
        c.stroke(&format!("M{x} {y}q{:.1} -5 {:.1} 0t{:.1} 0", w / 4.0, w / 2.0, w / 2.0), foam, 1.8);
    }
    boat(c, 128.0, 190.0, 0.8);
    boat(c, 228.0, 182.0, 0.55);
    // 모래밭의 파라솔
    for (x, y, s, color) in [(92.0, 300.0, 1.0, "#7b1f3d"), (168.0, 306.0, 1.1, "#96671a"), (318.0, 296.0, 0.95, "#7b1f3d")] {
        c.rect(x - 0.9, y - 24.0 * s, 1.8, 26.0 * s, l.pick("#8a7a66", "#54445a", "#7a759f"));
        c.path(
            &format!("M{:.1} {:.1}Q{x} {:.1} {:.1} {:.1}z", x - 21.0 * s, y - 18.0 * s, y - 42.0 * s, x + 21.0 * s, y - 18.0 * s),
            if l == Light::Night { "#3b2348" } else { color },
        );
        c.oval(x + 4.0, y + 3.0, 20.0 * s, 2.6 * s, l.pick("#d6c39b", "#a47a72", "#37355f"));
    }
}

/// 객실에서 보이는 풍경. 모르는 전망이면 바다를 그린다
pub fn window(view: &str, hour: u32) -> String {
    let light = Light::at(hour);
    let (draw, seed): (fn(&mut Canvas), u32) = match view {
        "정원" => (garden, 7),
        "공항 활주로" => (runway, 11),
        "전용 수영장" => (pool, 19),
        "해운대 시내" => (city, 23),
        "해운대 바다" => (beach, 29),
        _ => (bridge, 31),
    };
    let when = match light {
        Light::Day => "낮",
        Light::Dusk => "해 질 녘",
        Light::Night => "밤",
    };
    let label = view.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
    let mut c = Canvas {
        svg: format!("<svg class=\"pane\" viewBox=\"0 0 {W} {H}\" role=\"img\" aria-label=\"창밖으로 보이는 {label}, {when}\">"),
        light,
        dice: Dice(seed * 7919),
    };
    draw(&mut c);
    c.svg += "</svg>";
    c.svg
}

/// `07:00~22:00` 을 하루의 시작(오전 6시)부터 센 분으로 바꾼다. 24시간이면 하루 전체, 시각이 아니면 `None`
fn span(hours: &str) -> Option<(i32, i32)> {
    if hours == "24시간" {
        return Some((0, 1440));
    }
    let (a, b) = hours.split_once('~')?;
    let minute = |t: &str| {
        let (h, m) = t.split_once(':')?;
        Some(h.parse::<i32>().ok()? * 60 + m.parse::<i32>().ok()?)
    };
    let shift = |m: i32| (m - 360).rem_euclid(1440);
    let (from, mut to) = (shift(minute(a)?), shift(minute(b)?));
    if to <= from {
        to = 1440;
    }
    Some((from, to))
}

/// 업장 하나의 하루. 오전 6시부터 다음 날 오전 6시까지 열린 시간을 흰 띠로 보여 준다
pub struct DayRow {
    pub name: String,
    pub hours: String,
    pub open: bool,
    pub svg: String,
}

/// `today` 는 오늘 문을 여는 날인지. 주말에만 여는 업장이 있다
pub fn day_row(name: &str, hours: &str, today: bool, hour: u32, minute: u32) -> DayRow {
    let now = (hour as i32 * 60 + minute as i32 - 360).rem_euclid(1440);
    let mut svg = String::from("<svg class=\"day-track\" viewBox=\"0 0 1440 24\" preserveAspectRatio=\"none\" aria-hidden=\"true\">");
    let bar = span(hours).filter(|_| today);
    if let Some((from, to)) = bar {
        _ = write!(svg, "<rect class=\"open\" x=\"{from}\" y=\"4\" width=\"{}\" height=\"16\"/>", to - from);
    }
    _ = write!(svg, "<rect class=\"now\" x=\"{}\" y=\"0\" width=\"5\" height=\"24\"/></svg>", now - 2);
    DayRow { name: name.into(), hours: hours.into(), open: bar.is_some_and(|(a, b)| (a..b).contains(&now)), svg }
}

/// 멤버십 등급 표시: 다섯 층 건물에서 불 켜진 층이 등급만큼 늘어난다
pub fn tier(level: i32) -> String {
    let mut svg = String::from(
        "<svg viewBox=\"0 0 48 60\" aria-hidden=\"true\"><path d=\"M8 60V8h32v52z\" fill=\"#1f1b36\"/><path d=\"M6 8h36V5H6z\" fill=\"#1f1b36\"/>",
    );
    for floor in 0..5 {
        let y = 48 - floor * 10;
        for col in 0..3 {
            _ = write!(
                svg,
                "<rect x=\"{}\" y=\"{y}\" width=\"6\" height=\"6\" fill=\"{}\"/>",
                12 + col * 9,
                if floor < level { "#f3c86b" } else { "#4b4568" }
            );
        }
    }
    svg += "</svg>";
    svg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_hours_become_minutes_from_six() {
        assert_eq!(span("07:00~22:00"), Some((60, 960)));
        assert_eq!(span("21:00~05:00"), Some((900, 1380)), "자정을 넘긴 업장");
        assert_eq!(span("09:00~24:00"), Some((180, 1080)));
        assert_eq!(span("06:00~06:00"), Some((0, 1440)));
        assert_eq!((span("24시간"), span("행사별")), (Some((0, 1440)), None));
    }

    #[test]
    fn open_now() {
        assert!(day_row("a", "21:00~05:00", true, 2, 0).open);
        assert!(!day_row("a", "21:00~05:00", true, 5, 0).open);
        assert!(!day_row("a", "행사별", true, 12, 0).open);
        assert!(!day_row("a", "21:00~05:00", false, 22, 0).open, "오늘 쉬는 업장");
    }

    #[test]
    fn scenes_are_stable_and_free_of_inline_style() {
        for view in ["정원", "공항 활주로", "바다", "전용 수영장", "해운대 시내", "해운대 바다"] {
            for hour in [2, 12, 18] {
                let svg = window(view, hour);
                assert_eq!(svg, window(view, hour), "{view}: 새로 고쳐도 같은 그림이어야 한다");
                assert!(!svg.contains("style=") && !svg.contains("NaN") && svg.ends_with("</svg>"), "{view} {hour}");
                assert!(!svg.contains("fill=\"\""), "{view} {hour}: 빈 색");
            }
        }
    }
}
