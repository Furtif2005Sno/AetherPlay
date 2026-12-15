//! Filters of a console's games: a side panel opened with X on the console
//! page (B closes it, X inside clears everything). RomM filters on the
//! server (`/api/roms`); "Sur cet appareil" sends the ids of the games
//! downloaded here. One value per list (Genre, Joueurs…), "Tous" by default.

use super::*;
use crate::settings::Pick;

/// Sort choices: label, RomM `order_by`, `order_dir`.
pub const SORTS: [(&str, &str, &str); 6] = [
    ("Nom (A → Z)", "name", "asc"),
    ("Nom (Z → A)", "name", "desc"),
    ("Ajoutés récemment", "created_at", "desc"),
    ("Joués récemment", "last_played", "desc"),
    ("Date de sortie", "first_release_date", "desc"),
    ("Mieux notés", "average_rating", "desc"),
];

/// Lists of the panel: label, RomM query key, key in `/api/roms/filter-values`.
const LISTS: [(&str, &str, &str); 5] = [
    ("Genre", "genres", "genres"),
    ("Joueurs", "player_counts", "player_counts"),
    ("Région", "regions", "regions"),
    ("Langue", "languages", "languages"),
    ("Statut", "statuses", ""),
];

const STATUSES: [(&str, &str); 5] = [
    ("incomplete", "Inachevé"),
    ("finished", "Terminé"),
    ("completed_100", "Complété à 100 %"),
    ("retired", "Abandonné"),
    ("never_playing", "Ne jouera jamais"),
];

#[derive(Default, Clone, PartialEq)]
pub struct Filters {
    pub local: bool,
    pub favorite: bool,
    /// One chosen value per list of LISTS (None: all).
    pub lists: [Option<String>; 5],
    pub sort: usize,
}

impl Filters {
    pub fn active(&self) -> bool {
        self.local || self.favorite || self.lists.iter().any(Option::is_some)
    }

    /// Query parameters for `/api/roms`, or None when nothing can match
    /// (no game on this device).
    pub fn query(&self, local: &std::collections::HashSet<u64>) -> Option<Vec<(&'static str, String)>> {
        let (_, by, dir) = SORTS[self.sort.min(SORTS.len() - 1)];
        let mut q = vec![("order_by", by.to_string()), ("order_dir", dir.to_string())];
        if self.local {
            if local.is_empty() {
                return None;
            }
            q.extend(local.iter().take(500).map(|id| ("rom_ids", id.to_string())));
        }
        if self.favorite {
            q.push(("favorite", "true".into()));
        }
        for (v, (_, key, _)) in self.lists.iter().zip(LISTS) {
            if let Some(v) = v {
                q.push((key, v.clone()));
            }
        }
        Some(q)
    }
}

#[derive(Clone)]
pub enum FPick {
    List(usize, Option<String>),
    Sort(usize),
}

#[derive(Default)]
pub struct State {
    pub f: Filters,
    pub open: bool,
    pub focus: usize,
    /// `/api/roms/filter-values` of this platform id.
    pub values: Option<(u64, Value)>,
}

/// Panel rows: 0 Sur cet appareil, 1 Favoris, 2-6 LISTS, 7 Tri, 8 Tout effacer.
const ROWS: usize = 9;

impl App {
    /// A new console: no filter.
    pub fn filters_reset(&mut self) {
        self.flt.f = Filters::default();
        self.flt.open = false;
    }

    pub fn filters_open(&mut self) {
        self.flt.open = true;
        self.flt.focus = 0;
        let Some(p) = self.plat.clone() else { return };
        if self.flt.values.as_ref().is_some_and(|(id, _)| *id == p.id) {
            return;
        }
        let Some(api) = api() else { return };
        rt().spawn(async move {
            let res = api.filter_values(p.id).await;
            post(move |app| match res {
                Ok(v) => app.flt.values = Some((p.id, v)),
                Err(e) => app.notify("Filtres", &e, 1),
            });
        });
    }

    /// The games again, with the current filters.
    fn filters_apply(&mut self) {
        self.games.clear();
        self.games_total = 0;
        self.games_focus = 0;
        self.scroll[4] = 0.0;
        self.followed[4] = -1;
        self.pages_loading.clear();
        self.load_page(0);
    }

    fn list_values(&self, i: usize) -> Vec<(String, String)> {
        let (_, _, key) = LISTS[i];
        if key.is_empty() {
            return STATUSES.iter().map(|(k, l)| (k.to_string(), l.to_string())).collect();
        }
        let Some((_, v)) = &self.flt.values else { return Vec::new() };
        let mut out: Vec<(String, String)> = v[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str().or_else(|| x["name"].as_str()).map(str::to_owned))
            .map(|s| (s.clone(), s))
            .collect();
        out.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
        out.dedup();
        out
    }

    fn list_label(&self, i: usize) -> String {
        match &self.flt.f.lists[i] {
            None => "Tous".into(),
            Some(v) => self.list_values(i).into_iter().find(|(k, _)| k == v).map(|(_, l)| l).unwrap_or(v.clone()),
        }
    }

    fn filters_choose(&mut self, row: usize) {
        match row {
            0 => {
                self.flt.f.local = !self.flt.f.local;
                self.filters_apply();
            }
            1 => {
                self.flt.f.favorite = !self.flt.f.favorite;
                self.filters_apply();
            }
            2..=6 => {
                let i = row - 2;
                let cur = self.flt.f.lists[i].clone();
                let values = self.list_values(i);
                if values.is_empty() && self.flt.values.is_none() {
                    self.notify("Filtres", "Valeurs pas encore chargées, réessaie dans un instant.", 0);
                    return;
                }
                let mark = |on: bool| if on { "●" } else { "○" };
                let mut items = vec![(format!("{}  Tous", mark(cur.is_none())), Pick::Filter(FPick::List(i, None)))];
                let mut focus = 0;
                for (k, (v, l)) in values.into_iter().enumerate() {
                    if cur.as_deref() == Some(v.as_str()) {
                        focus = k + 1;
                    }
                    items.push((format!("{}  {l}", mark(cur.as_deref() == Some(v.as_str()))), Pick::Filter(FPick::List(i, Some(v)))));
                }
                self.open_picker(LISTS[i].0, items, focus);
            }
            7 => {
                let items = SORTS
                    .iter()
                    .enumerate()
                    .map(|(k, (l, ..))| (format!("{}  {l}", if k == self.flt.f.sort { "●" } else { "○" }), Pick::Filter(FPick::Sort(k))))
                    .collect();
                self.open_picker("Trier par", items, self.flt.f.sort);
            }
            _ => self.filters_clear(),
        }
    }

    fn filters_clear(&mut self) {
        if self.flt.f != Filters::default() {
            self.flt.f = Filters::default();
            self.filters_apply();
        }
    }

    pub fn filter_pick(&mut self, p: FPick) {
        match p {
            FPick::List(i, v) => self.flt.f.lists[i] = v,
            FPick::Sort(k) => self.flt.f.sort = k,
        }
        self.filters_apply();
    }

    /// Controller / keyboard while the panel is open.
    pub fn filters_action(&mut self, a: Action) -> bool {
        if !self.flt.open || self.screen != Screen::Platform {
            return false;
        }
        match a {
            Action::Up => self.flt.focus = self.flt.focus.saturating_sub(1),
            Action::Down => self.flt.focus = (self.flt.focus + 1).min(ROWS - 1),
            Action::A => self.filters_choose(self.flt.focus),
            Action::X => self.filters_clear(),
            Action::B | Action::Left => self.flt.open = false,
            _ => {}
        }
        true
    }

    pub fn filters_clicked(&mut self, row: usize) {
        self.flt.focus = row;
        self.filters_choose(row);
    }

    pub fn render_filters(&self) {
        let f = &self.flt.f;
        let yes = |b: bool| if b { "Oui" } else { "Non" }.to_string();
        let mut rows = vec![
            FRow { title: "Sur cet appareil".into(), value: yes(f.local).into(), toggle: true, on: f.local },
            FRow { title: "Favoris".into(), value: yes(f.favorite).into(), toggle: true, on: f.favorite },
        ];
        for (i, (l, ..)) in LISTS.iter().enumerate() {
            rows.push(FRow { title: (*l).into(), value: self.list_label(i).into(), toggle: false, on: f.lists[i].is_some() });
        }
        rows.push(FRow { title: "Trier par".into(), value: SORTS[f.sort].0.into(), toggle: false, on: f.sort != 0 });
        rows.push(FRow { title: "Tout effacer".into(), value: "".into(), toggle: false, on: false });
        let ui = &self.ui;
        sync(&self.models.filters, rows);
        ui.set_flt_rows(ModelRc::from(self.models.filters.clone()));
        ui.set_flt_open(self.flt.open && self.screen == Screen::Platform);
        ui.set_flt_focus(self.flt.focus as i32);
        ui.set_flt_active(f.active() || f.sort != 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_has_the_chosen_filters() {
        let mut f = Filters::default();
        let none = std::collections::HashSet::new();
        assert_eq!(f.query(&none).unwrap(), vec![("order_by", "name".to_string()), ("order_dir", "asc".to_string())]);
        f.favorite = true;
        f.lists[1] = Some("2".into());
        f.sort = 2;
        let q = f.query(&none).unwrap();
        assert!(q.contains(&("favorite", "true".into())) && q.contains(&("player_counts", "2".into())));
        assert!(q.contains(&("order_by", "created_at".into())));
        f.local = true;
        assert!(f.query(&none).is_none());
        let here: std::collections::HashSet<u64> = [7].into();
        assert!(f.query(&here).unwrap().contains(&("rom_ids", "7".into())));
    }
}
