//! All that is read, in English and Ukrainian.
use crate::item::{Affix, Item};
use sc_3d::Txt;

pub type T = [&'static str; 2];
static mut UK: bool = false;

pub fn set(ukrainian: bool) {
    // SAFETY: single-threaded, set once at the start.
    unsafe { UK = ukrainian }
}
pub fn tr(t: T) -> &'static str {
    // SAFETY: as above
    t[unsafe { UK } as usize]
}

/// A line put together without memory of its own.
#[derive(Clone, Copy)]
pub struct Line {
    b: [u8; 160],
    n: usize,
}
impl Line {
    pub const fn new() -> Self {
        Line { b: [0; 160], n: 0 }
    }
    pub fn s(mut self, s: &str) -> Self {
        for c in s.chars() {
            let l = c.len_utf8();
            if self.n + l > self.b.len() {
                break;
            }
            c.encode_utf8(&mut self.b[self.n..]);
            self.n += l;
        }
        self
    }
    pub fn t(self, t: T) -> Self {
        self.s(tr(t))
    }
    pub fn n(self, n: i32) -> Self {
        let me = if n < 0 { self.s("-") } else { self };
        me.s(Txt::new().n(n.unsigned_abs()).as_str())
    }
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}

pub const TITLE: T = ["Emberdeep", "Остання жарина"];
pub const CLASSES: [T; 2] = [["Warrior", "Воїн"], ["Mage", "Маг"]];
pub const CLASS_ABOUT: [T; 2] = [
    ["Tough, fights close. * dash through foes, # whirl.", "Міцний, б'ється зблизька. * ривок крізь ворогів, # вихор."],
    ["Frail, strikes from afar. * blink with a blast, # ring of frost.", "Тендітний, б'є здалеку. * стрибок із вибухом, # крижане коло."],
];

/// Name, what it does.
pub const POWERS: [(T, T); crate::game::POWERS] = [
    (["Brand", "Тавро"], ["Every blow sets on fire", "Кожен удар підпалює"]),
    (["Pyre", "Вогнище"], ["Burning foes blow up when they die", "Ті, що горять, вибухають, гинучи"]),
    (["Bellows", "Міхи"], ["Foes feed the ember twice as well", "Вороги живлять жарину вдвічі краще"]),
    (["Wick", "Ґніт"], ["The ember lasts 30% longer", "Жарина тліє на 30% довше"]),
    (["Rime", "Іній"], ["Every blow slows down", "Кожен удар сповільнює"]),
    (["Shatter", "Друзки"], ["+60% damage to slowed and frozen", "+60% шкоди сповільненим і замерзлим"]),
    (["Ice skin", "Крижана шкіра"], ["When hurt, freezes those around. 8 s", "Рана заморожує всіх поруч. Раз на 8 с"]),
    (["Cold heart", "Холодне серце"], ["+25 life", "+25 здоров'я"]),
    (["Leech", "П'явка"], ["+2 life for each kill", "+2 здоров'я за кожного вбитого"]),
    (["Rage", "Лють"], ["The less life, the harder the blows: up to +70%", "Що менше здоров'я, то сильніші удари: до +70%"]),
    (["Thorns", "Шипи"], ["Whoever hits you is hurt", "Хто вдарив, той поранився"]),
    (["Phoenix", "Фенікс"], ["Once in a descent you rise from the dead", "Раз за спуск ви повстаєте з мертвих"]),
    (["Chain", "Ланцюг"], ["Blows jump to another foe", "Удари перескакують на іншого ворога"]),
    (["Tailwind", "Попутний вітер"], ["+18% speed", "+18% швидкості"]),
    (["Echo", "Відлуння"], ["One blow in five lands twice", "Один удар із п'яти подвійний"]),
    (["Static", "Статика"], ["Skills throw lightning at three foes", "Уміння б'ють блискавкою трьох ворогів"]),
    (["Magnet", "Магніт"], ["Coins fly to you, +25% gold", "Монети летять до вас, +25% золота"]),
    (["Midas", "Мідас"], ["Gold you carry adds damage: up to +60%", "Золото при собі додає шкоди: до +60%"]),
    (["Scent", "Нюх"], ["Chests and the gate are on the map", "Скрині та брама видно на мапі"]),
    (["Flask", "Фляга"], ["Carry 2 potions more", "Можна нести на 2 зілля більше"]),
    (["Long arm", "Довга рука"], ["Blows reach farther", "Удари дістають далі"]),
    (["Cyclone", "Циклон"], ["The whirl lasts twice as long", "Вихор триває вдвічі довше"]),
    (["Trident", "Тризубець"], ["Three bolts instead of one", "Три стріли замість однієї"]),
    (["Needle", "Голка"], ["Bolts go through foes", "Стріли пролітають крізь ворогів"]),
];
/// Kinds of powers, and what three of one kind give.
pub const KINDS: [(T, T); 5] = [
    (["Fire", "Вогонь"], ["fire burns twice as hard", "вогонь пече вдвічі дужче"]),
    (["Frost", "Мороз"], ["cold may freeze", "холод може заморозити"]),
    (["Blood", "Кров"], ["+25% attack speed", "+25% швидкості атаки"]),
    (["Storm", "Буря"], ["+20% chance of a hard blow", "+20% шансу влучного удару"]),
    (["Greed", "Жадоба"], ["+50% gold", "+50% золота"]),
];

pub const OMENS: [(T, T); 10] = [
    (["Calm", "Тиша"], ["Fewer foes, wounds heal by a third", "Менше ворогів, загоїться третина ран"]),
    (["Swarm", "Рій"], ["Many more foes, more gold", "Значно більше ворогів, більше золота"]),
    (["Gloom", "Морок"], ["The ember dies faster, one more brazier", "Жарина згасає швидше, на жаровню більше"]),
    (["Frenzy", "Шал"], ["Foes are quick, +60% gold", "Вороги швидкі, +60% золота"]),
    (["Giants", "Велетні"], ["Few foes, but mighty; more loot", "Ворогів мало, але могутні; більше луту"]),
    (["Drought", "Посуха"], ["No potions, but better things", "Немає зіль, зате речі кращі"]),
    (["Hoard", "Схованка"], ["Three chests more", "На три скрині більше"]),
    (["Wild hunt", "Дике полювання"], ["Many champions, rare things", "Багато ватажків, рідкісні речі"]),
    (["Snares", "Пастки"], ["Spikes everywhere, +50% gold", "Скрізь шипи, +50% золота"]),
    (["Masks", "Маски"], ["Do not trust the chests", "Не вірте скриням"]),
];

const WEAPONS: [T; 6] = [["Sword", "Меч"], ["Axe", "Сокира"], ["Hammer", "Молот"], ["Staff", "Посох"], ["Wand", "Жезл"], ["Orb", "Сфера"]];
const ARMOURS: [T; 5] = [["Helmet", "Шолом"], ["Armour", "Обладунок"], ["Boots", "Чоботи"], ["Ring", "Перстень"], ["Amulet", "Амулет"]];
pub const RARITIES: [T; 4] = [["common", "звичайна річ"], ["magic", "чарівна річ"], ["rare", "рідкісна річ"], ["legendary", "легендарна річ"]];
/// "of ...", and the line in the description with its sign.
const AFFIXES: [(T, T, &str); 16] = [
    (["of ruin", "руїни"], ["damage", "шкоди"], "%"),
    (["of haste", "поспіху"], ["attack speed", "швидкості атаки"], "%"),
    (["of life", "життя"], ["life", "здоров'я"], ""),
    (["of iron", "заліза"], ["armour", "броні"], "%"),
    (["of the eye", "влучності"], ["chance of a hard blow", "шансу влучного удару"], "%"),
    (["of wrath", "гніву"], ["hard blow", "сили влучного удару"], "%"),
    (["of blood", "крові"], ["life for a kill", "здоров'я за вбитого"], ""),
    (["of wind", "вітру"], ["speed", "швидкості"], "%"),
    (["of greed", "жадоби"], ["gold", "золота"], "%"),
    (["of coal", "вугілля"], ["ember life", "тривалості жарини"], "%"),
    (["of art", "хисту"], ["skill damage", "шкоди вмінь"], "%"),
    (["of flame", "полум'я"], ["chance to burn", "шансу підпалити"], "%"),
    (["of frost", "морозу"], ["chance to slow", "шансу сповільнити"], "%"),
    (["of storm", "бурі"], ["chance of lightning", "шансу блискавки"], "%"),
    (["of thorns", "шипів"], ["damage to attackers", "шкоди нападникам"], ""),
    (["of luck", "удачі"], ["luck in finds", "удачі у знахідках"], "%"),
];

pub fn item_name(i: &Item) -> Line {
    let base = if i.slot == 0 { WEAPONS[i.base as usize % 6] } else { ARMOURS[(i.slot as usize - 1).min(4)] };
    let l = Line::new().t(base);
    if i.power > 0 {
        return l.s(" «").t(POWERS[i.power as usize - 1].0).s("»");
    }
    match i.affixes().next() {
        Some((a, _)) => l.s(" ").t(AFFIXES[a].0),
        None => l,
    }
}
pub fn affix_line((a, v): (usize, i32)) -> Line {
    Line::new().s("+").n(v).s(AFFIXES[a].2).s(" ").t(AFFIXES[a].1)
}
pub fn main_line(i: &Item) -> Option<Line> {
    let l = Line::new().n(i.main()).s(" ");
    match i.slot {
        0 => Some(l.t(["strength", "сили"]).s([["", ""], [", slower", ", повільніша"], [", slow", ", повільний"], ["", ""]][(i.base as usize % 3).min(2)][lang()])),
        1..=3 => Some(l.t(["armour", "броні"])),
        _ => None,
    }
}
fn lang() -> usize {
    (tr(["e", "u"]) == "u") as usize
}
/// Only so that the list above cannot get out of step.
const _: () = assert!(Affix::Find as usize + 1 == AFFIXES.len());

pub const BOSSES: [T; 3] = [["Bone King", "Кістяний король"], ["Mother of Slime", "Матір слизу"], ["Eye of Night", "Око ночі"]];

pub const HELP: [T; 5] = [
    ["Your ember is light, time and magic. It dies slowly, and skills eat it. When it is out, the Shade comes.",
     "Жарина – це світло, час і магія. Вона поволі згасає, а вміння її їдять. Коли згасне, прийде Тінь."],
    ["Kills, braziers and burnt things feed it. Burn what you do not need: # in the bag.",
     "Її живлять убиті вороги, жаровні та спалені речі. Паліть зайве: # у рюкзаку."],
    ["At each gate choose: carry the treasure home, or go deeper behind one of two omens. The dead lose their things and most of the gold.",
     "Біля кожної брами вибір: винести скарб додому чи йти глибше під одну з двох прикмет. Мертві втрачають речі й більшість золота."],
    ["A level brings a gift. Three gifts of one kind wake its power; legendary things count too.",
     "Рівень дає дар. Три дари одного роду будять його силу; легендарні речі теж рахуються."],
    ["Move: arrows or 1-9. Hit: OK or 5, hold it. Skills: * and #. Potion: 0. Bag: left key. Map: right key. Pause: call key.",
     "Рух: стрілки або 1-9. Удар: OK або 5, можна тримати. Уміння: * і #. Зілля: 0. Рюкзак: ліва клавіша. Мапа: права. Пауза: виклик."],
];

#[cfg(test)]
pub fn everything() -> Vec<&'static str> {
    let mut v: Vec<T> = vec![TITLE];
    v.extend(CLASSES.iter().chain(&CLASS_ABOUT).chain(&WEAPONS).chain(&ARMOURS).chain(&RARITIES).chain(&BOSSES).chain(&HELP));
    v.extend(POWERS.iter().chain(&KINDS).chain(&OMENS).flat_map(|p| [p.0, p.1]).chain(AFFIXES.iter().flat_map(|a| [a.0, a.1])));
    v.into_iter().flatten().collect()
}
