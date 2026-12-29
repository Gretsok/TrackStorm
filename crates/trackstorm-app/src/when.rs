//! Dates et heures, comme on les lit : locales, courtes. Les échéances sont des jours, sans heure
//! ni fuseau.

use crate::rows::Moment;
use jiff::{
    Timestamp, ToSpan,
    civil::{Date, DateTime},
    tz::{Offset, TimeZone},
};
use trackstorm_core::Millis;
use trackstorm_i18n::Lang;

/// Fuseau de l'affichage. Les tests fixent le leur.
#[derive(Clone, Copy, Debug)]
pub enum Zone {
    Local,
    Fixed(Offset),
}

const MONTHS: [&str; 12] = [
    "date.m1", "date.m2", "date.m3", "date.m4", "date.m5", "date.m6", "date.m7", "date.m8",
    "date.m9", "date.m10", "date.m11", "date.m12",
];
const LONG_MONTHS: [&str; 12] = [
    "date.l1", "date.l2", "date.l3", "date.l4", "date.l5", "date.l6", "date.l7", "date.l8",
    "date.l9", "date.l10", "date.l11", "date.l12",
];
pub const WEEKDAYS: [&str; 7] = [
    "date.d1", "date.d2", "date.d3", "date.d4", "date.d5", "date.d6", "date.d7",
];

impl Zone {
    fn at(self, at: Millis) -> DateTime {
        let at = Timestamp::from_millisecond(at).unwrap_or_default();
        let offset = match self {
            Self::Fixed(offset) => offset,
            Self::Local => TimeZone::system().to_offset(at),
        };
        offset.to_datetime(at)
    }

    pub fn day(self, at: Millis) -> Date {
        self.at(at).date()
    }

    pub fn moment(self, now: Millis) -> Moment {
        let today = self.day(now);
        Moment {
            now,
            today: iso(today),
            in_a_week: iso(plus(today, 7)),
        }
    }

    /// `21:34`.
    pub fn clock(self, at: Millis) -> String {
        let at = self.at(at);
        format!("{:02}:{:02}", at.hour(), at.minute())
    }

    /// L'heure pour aujourd'hui, le jour sinon : la place d'une cellule.
    pub fn short(self, lang: Lang, at: Millis, now: Millis) -> String {
        let (day, today) = (self.day(at), self.day(now));
        if day == today {
            self.clock(at)
        } else {
            day_text(lang, day, today)
        }
    }
}

pub fn iso(day: Date) -> String {
    day.to_string()
}

pub fn parse(text: &str) -> Option<Date> {
    text.parse().ok()
}

pub fn plus(day: Date, days: i64) -> Date {
    day.checked_add(days.days()).unwrap_or(day)
}

fn month_index(day: Date) -> usize {
    day.month() as usize - 1
}

/// « Aujourd'hui », « Hier », « 12 janv. », avec l'année si on pouvait s'y tromper.
pub fn day_text(lang: Lang, day: Date, today: Date) -> String {
    let away = (day - today).get_days();
    match away {
        0 => return lang.tr("date.today").to_owned(),
        1 => return lang.tr("date.tomorrow").to_owned(),
        -1 => return lang.tr("date.yesterday").to_owned(),
        _ => {}
    }
    let args = [
        ("day", &*day.day().to_string()),
        ("month", lang.tr(MONTHS[month_index(day)])),
        ("year", &*day.year().to_string()),
    ];
    let key = if day.year() == today.year() || away.abs() < 180 {
        "date.day_month"
    } else {
        "date.day_month_year"
    };
    lang.tr_with(key, &args)
}

/// « lun. 12 janv. » : à côté de « Demain ».
pub fn short_day(lang: Lang, day: Date) -> String {
    let weekday = lang.tr(WEEKDAYS[day.weekday().to_monday_zero_offset() as usize]);
    let args = [
        ("day", &*day.day().to_string()),
        ("month", lang.tr(MONTHS[month_index(day)])),
    ];
    format!("{weekday} {}", lang.tr_with("date.day_month", &args))
}

/// « 12 janv. 2027 » : dans un journal, « demain » ne le reste pas.
pub fn long_day(lang: Lang, day: Date) -> String {
    let args = [
        ("day", &*day.day().to_string()),
        ("month", lang.tr(MONTHS[month_index(day)])),
        ("year", &*day.year().to_string()),
    ];
    lang.tr_with("date.day_month_year", &args)
}

/// « janvier 2027 ».
pub fn month_text(lang: Lang, day: Date) -> String {
    format!("{} {}", lang.tr(LONG_MONTHS[month_index(day)]), day.year())
}

/// Les six semaines, du lundi au dimanche, qui montrent le mois de `day`.
pub fn weeks(day: Date) -> [Date; 42] {
    let first = day.first_of_month();
    let start = plus(first, -i64::from(first.weekday().to_monday_zero_offset()));
    std::array::from_fn(|i| plus(start, i as i64))
}

/// Le premier jour du mois d'avant ou d'après.
pub fn other_month(day: Date, forward: bool) -> Date {
    let first = day.first_of_month();
    plus(first, if forward { 32 } else { -1 }).first_of_month()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Date {
        parse(text).unwrap()
    }

    #[test]
    fn an_hour_is_shown_in_its_own_time_zone() {
        // 2027-01-15 22:30 en temps universel ; déjà le 16 à Paris.
        let at = 1_800_052_200_000;
        let paris = Zone::Fixed(Offset::constant(2));
        assert_eq!(paris.clock(at), "00:30");
        assert_eq!(paris.moment(at).today, "2027-01-16");
        assert_eq!(paris.moment(at).in_a_week, "2027-01-23");
        let utc = Zone::Fixed(Offset::UTC);
        assert_eq!(utc.short(Lang::Fr, at, at + 60_000), "22:30");
        assert_eq!(utc.short(Lang::Fr, at, at + 86_400_000), "Hier");
    }

    #[test]
    fn days_are_named_when_near_and_dated_when_far() {
        let today = day("2027-01-15");
        let text = |d| day_text(Lang::Fr, day(d), today);
        assert_eq!(text("2027-01-15"), "Aujourd’hui");
        assert_eq!(text("2027-01-16"), "Demain");
        assert_eq!(text("2027-03-02"), "2 mars");
        assert_eq!(text("2026-12-28"), "28 déc.");
        assert_eq!(text("2025-12-28"), "28 déc. 2025");
    }

    #[test]
    fn a_month_fills_six_weeks_from_monday() {
        let weeks = weeks(day("2027-01-15"));
        assert_eq!(iso(weeks[0]), "2026-12-28");
        assert_eq!(iso(weeks[41]), "2027-02-07");
        assert_eq!(iso(other_month(day("2027-01-31"), true)), "2027-02-01");
        assert_eq!(iso(other_month(day("2027-01-31"), false)), "2026-12-01");
    }
}
