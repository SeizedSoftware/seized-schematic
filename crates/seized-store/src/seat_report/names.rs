//! Names of weekdays and months, and dates, in the languages of a usage report (SYS-034).

/// A language's names, each list in order and separated by blanks; weekdays from Monday on.
pub struct Names {
    /// The numbers Windows has for it.
    numbers: &'static [&'static str],
    pub code: &'static str,
    /// The date as strftime writes it for `%x`.
    pub date: &'static str,
    days: &'static str,
    short_days: &'static str,
    months: &'static str,
    short_months: &'static str,
}

impl Names {
    /// The language `text` names: `1031`, `de-DE` or `de`.
    pub fn of(text: &str) -> Option<&'static Names> {
        let short = text.split(['-', '_']).next().unwrap_or("").to_lowercase();
        ALL.iter()
            .find(|l| l.numbers.contains(&text) || l.code == short)
    }

    /// The name of weekday `n`, 0 for Monday.
    pub fn day(&self, n: u32, short: bool) -> &'static str {
        nth(if short { self.short_days } else { self.days }, n)
    }

    /// The name of month `n`, 0 for January.
    pub fn month(&self, n: u32, short: bool) -> &'static str {
        nth(
            if short {
                self.short_months
            } else {
                self.months
            },
            n,
        )
    }
}

fn nth(names: &'static str, n: u32) -> &'static str {
    names.split(' ').nth(n as usize).unwrap_or("")
}

const CJK_MONTHS: &str = "1月 2月 3月 4月 5月 6月 7月 8月 9月 10月 11月 12月";
const KOREAN_MONTHS: &str = "1월 2월 3월 4월 5월 6월 7월 8월 9월 10월 11월 12월";

/// English first: it is what a report without a language has.
pub static ALL: [Names; 16] = [
    Names {
        numbers: &["1033"],
        code: "en",
        date: "%Y-%m-%d",
        days: "Monday Tuesday Wednesday Thursday Friday Saturday Sunday",
        short_days: "Mon Tue Wed Thu Fri Sat Sun",
        months: "January February March April May June July August September October November December",
        short_months: "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec",
    },
    Names {
        numbers: &["1031"],
        code: "de",
        date: "%d.%m.%Y",
        days: "Montag Dienstag Mittwoch Donnerstag Freitag Samstag Sonntag",
        short_days: "Mo Di Mi Do Fr Sa So",
        months: "Januar Februar März April Mai Juni Juli August September Oktober November Dezember",
        short_months: "Jan Feb Mär Apr Mai Jun Jul Aug Sep Okt Nov Dez",
    },
    Names {
        numbers: &["1029"],
        code: "cs",
        date: "%d.%m.%Y",
        days: "pondělí úterý středa čtvrtek pátek sobota neděle",
        short_days: "po út st čt pá so ne",
        months: "leden únor březen duben květen červen červenec srpen září říjen listopad prosinec",
        short_months: "led úno bře dub kvě čvn čvc srp zář říj lis pro",
    },
    Names {
        numbers: &["1030"],
        code: "da",
        date: "%d-%m-%Y",
        days: "mandag tirsdag onsdag torsdag fredag lørdag søndag",
        short_days: "man tir ons tor fre lør søn",
        months: "januar februar marts april maj juni juli august september oktober november december",
        short_months: "jan feb mar apr maj jun jul aug sep okt nov dec",
    },
    Names {
        numbers: &["3082", "1034"],
        code: "es",
        date: "%d/%m/%Y",
        days: "lunes martes miércoles jueves viernes sábado domingo",
        short_days: "lun mar mié jue vie sáb dom",
        months: "enero febrero marzo abril mayo junio julio agosto septiembre octubre noviembre diciembre",
        short_months: "ene feb mar abr may jun jul ago sep oct nov dic",
    },
    Names {
        numbers: &["1036"],
        code: "fr",
        date: "%d/%m/%Y",
        days: "lundi mardi mercredi jeudi vendredi samedi dimanche",
        short_days: "lun mar mer jeu ven sam dim",
        months: "janvier février mars avril mai juin juillet août septembre octobre novembre décembre",
        short_months: "janv févr mars avr mai juin juil août sept oct nov déc",
    },
    Names {
        numbers: &["1038"],
        code: "hu",
        date: "%Y.%m.%d",
        days: "hétfő kedd szerda csütörtök péntek szombat vasárnap",
        short_days: "H K Sze Cs P Szo V",
        months: "január február március április május június július augusztus szeptember október november december",
        short_months: "jan feb márc ápr máj jún júl aug szept okt nov dec",
    },
    Names {
        numbers: &["1040"],
        code: "it",
        date: "%d/%m/%Y",
        days: "lunedì martedì mercoledì giovedì venerdì sabato domenica",
        short_days: "lun mar mer gio ven sab dom",
        months: "gennaio febbraio marzo aprile maggio giugno luglio agosto settembre ottobre novembre dicembre",
        short_months: "gen feb mar apr mag giu lug ago set ott nov dic",
    },
    Names {
        numbers: &["1042"],
        code: "ko",
        date: "%Y-%m-%d",
        days: "월요일 화요일 수요일 목요일 금요일 토요일 일요일",
        short_days: "월 화 수 목 금 토 일",
        months: KOREAN_MONTHS,
        short_months: KOREAN_MONTHS,
    },
    Names {
        numbers: &["1043"],
        code: "nl",
        date: "%d-%m-%Y",
        days: "maandag dinsdag woensdag donderdag vrijdag zaterdag zondag",
        short_days: "ma di wo do vr za zo",
        months: "januari februari maart april mei juni juli augustus september oktober november december",
        short_months: "jan feb mrt apr mei jun jul aug sep okt nov dec",
    },
    Names {
        numbers: &["1045"],
        code: "pl",
        date: "%d.%m.%Y",
        days: "poniedziałek wtorek środa czwartek piątek sobota niedziela",
        short_days: "pon wt śr czw pt sob niedz",
        months: "styczeń luty marzec kwiecień maj czerwiec lipiec sierpień wrzesień październik listopad grudzień",
        short_months: "sty lut mar kwi maj cze lip sie wrz paź lis gru",
    },
    Names {
        numbers: &["1046", "2070"],
        code: "pt",
        date: "%d/%m/%Y",
        days: "segunda-feira terça-feira quarta-feira quinta-feira sexta-feira sábado domingo",
        short_days: "seg ter qua qui sex sáb dom",
        months: "janeiro fevereiro março abril maio junho julho agosto setembro outubro novembro dezembro",
        short_months: "jan fev mar abr mai jun jul ago set out nov dez",
    },
    Names {
        numbers: &["1049"],
        code: "ru",
        date: "%d.%m.%Y",
        days: "понедельник вторник среда четверг пятница суббота воскресенье",
        short_days: "пн вт ср чт пт сб вс",
        months: "январь февраль март апрель май июнь июль август сентябрь октябрь ноябрь декабрь",
        short_months: "янв фев мар апр май июн июл авг сен окт ноя дек",
    },
    Names {
        numbers: &["1053"],
        code: "sv",
        date: "%Y-%m-%d",
        days: "måndag tisdag onsdag torsdag fredag lördag söndag",
        short_days: "mån tis ons tors fre lör sön",
        months: "januari februari mars april maj juni juli augusti september oktober november december",
        short_months: "jan feb mars apr maj juni juli aug sep okt nov dec",
    },
    Names {
        numbers: &["2052"],
        code: "zh",
        date: "%Y/%m/%d",
        days: "星期一 星期二 星期三 星期四 星期五 星期六 星期日",
        short_days: "周一 周二 周三 周四 周五 周六 周日",
        months: "一月 二月 三月 四月 五月 六月 七月 八月 九月 十月 十一月 十二月",
        short_months: CJK_MONTHS,
    },
    Names {
        numbers: &["1041"],
        code: "ja",
        date: "%Y/%m/%d",
        days: "月曜日 火曜日 水曜日 木曜日 金曜日 土曜日 日曜日",
        short_days: "月 火 水 木 金 土 日",
        months: CJK_MONTHS,
        short_months: CJK_MONTHS,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_language_has_every_name() {
        for l in &ALL {
            for (list, n) in [
                (l.days, 7),
                (l.short_days, 7),
                (l.months, 12),
                (l.short_months, 12),
            ] {
                let names: Vec<&str> = list.split(' ').collect();
                assert_eq!(names.len(), n, "{}: {list}", l.code);
                assert!(names.iter().all(|n| !n.is_empty()), "{}: {list}", l.code);
            }
        }
        assert_eq!(Names::of("1031").unwrap().day(6, true), "So");
        assert_eq!(Names::of("nl-NL").unwrap().month(2, false), "maart");
        assert!(Names::of("tlh").is_none());
    }
}
