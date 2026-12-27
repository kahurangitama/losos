//! "How to play": pages of a heading and paragraphs. The numbers are those of `lib.rs`, `rules.rs` and `chronicle.rs`.
use crate::text::Lang;

pub const PAGES: usize = 9;
pub type Page = (&'static str, &'static [&'static str]);

pub fn page(lang: Lang, i: usize) -> Page {
    match lang {
        Lang::English => EN[i % PAGES],
        Lang::Ukrainian => UK[i % PAGES],
    }
}

const EN: [Page; PAGES] = [
    ("The goal", &[
        "You rule one of four kingdoms. Found cities, learn, trade and fight.",
        "Win as the last kingdom, or by wealth, by knowledge or by alliances.",
        "In the race the best score after 120 turns wins.",
        "What is needed: Menu, 9, 4.",
    ]),
    ("Keys", &[
        "Arrows: cursor. OK: take a unit, then go to a cell next to it.",
        "#: next unit that can move.",
        "0: end the turn. *: zoom.",
        "Left key: menu. Right key: what is here, or let the unit go.",
        "Call: royal council. End: save and leave.",
    ]),
    ("First steps", &[
        "Put the cursor on your city, press OK and choose what to build: a Settler is a good start.",
        "Choose a science: Menu, 2.",
        "Send the Scout to look around and end the turn with 0.",
        "Then found a second city.",
    ]),
    ("Cities", &[
        "A city lives off its own cell and the four around it: grass and grain feed, forest gives timber, hills give ore.",
        "Spare food makes it grow. More people bring more gold and science.",
        "A finished work also takes 5 gold, timber and, for troops, ore. Without them it waits.",
    ]),
    ("New cities", &[
        "Take a Settler at least 4 cells away from every city and off foreign land.",
        "With the cursor on it: Menu, 5. The Settler becomes the city.",
        "Every unit costs 1 gold a turn. When the gold is gone, troops leave.",
    ]),
    ("Units", &[
        "Scout: sees far, hills do not slow it.",
        "Archer and Siege hit 2 cells away.",
        "Pikeman beats Cavalry.",
        "Siege is best against cities.",
        "Caravan: 3 gold a turn near home.",
        "Nobody crosses water or mountains. Hills take 2 moves.",
    ]),
    ("War", &[
        "Declare war first: Menu, 3. Take a unit and press OK on the enemy.",
        "Next to you it strikes back. Forest and hills protect.",
        "A city falls when its defence is 0.",
        "Troops heal in your cities. Far from them they lose health every turn: watch the supply.",
    ]),
    ("Science, trade", &[
        "People and Academies bring science. It opens troops and buildings.",
        "Trade with those you are not at war with, if a road is open: up to 20 a turn with each. Allies sell cheaper.",
        "After learning Trade you can sign contracts: 5 units every 5 turns.",
    ]),
    ("Order and trust", &[
        "War, hunger, disasters and an empty treasury upset cities. At 12% they revolt: no building, half the income.",
        "A festival or relief costs 20 gold, the decree of your kingdom 30.",
        "Attack an ally and the others remember: they may refuse an alliance.",
    ]),
];

const UK: [Page; PAGES] = [
    ("Мета", &[
        "Ви правите однією з чотирьох держав. Засновуйте міста, вчіться, торгуйте й воюйте.",
        "Переможе остання держава або та, що досягне багатства, знань чи союзів.",
        "У грі на 120 ходів виграє найвищий рахунок.",
        "Що саме потрібно: Меню, 9, 4.",
    ]),
    ("Клавіші", &[
        "Стрілки: курсор. OK: взяти загін, потім перейти на сусідню клітинку.",
        "#: наступний загін, що має ходи.",
        "0: завершити хід. *: масштаб.",
        "Ліва: меню. Права: що тут є або відпустити загін.",
        "Дзвінок: рада. Відбій: зберегти й вийти.",
    ]),
    ("Перші кроки", &[
        "Наведіть курсор на своє місто, натисніть OK і оберіть, що будувати. Добрий початок: Поселенець.",
        "Оберіть науку: Меню, 2.",
        "Розвідником огляньте землі, а хід завершуйте клавішею 0.",
        "Далі заснуйте друге місто.",
    ]),
    ("Міста", &[
        "Місто живе зі своєї клітинки й чотирьох довкола: трава й зерно годують, ліс дає деревину, пагорби руду.",
        "Від зайвої їжі воно росте. Більше людей - більше золота й науки.",
        "Готова робота бере ще 5 золота, деревину, а для війська й руду. Без них вона чекає.",
    ]),
    ("Нові міста", &[
        "Відведіть Поселенця щонайменше на 4 клітинки від усіх міст і не на чужу землю.",
        "Курсор на ньому: Меню, 5. Поселенець стане містом.",
        "Кожен загін коштує 1 золото за хід. Скінчиться золото - військо розійдеться.",
    ]),
    ("Загони", &[
        "Розвідник: бачить далеко, пагорби його не спиняють.",
        "Лучник і Таран б'ють на 2 клітинки.",
        "Списник сильний проти Кінноти.",
        "Таран найкращий проти міст.",
        "Караван: 3 золота за хід біля своїх.",
        "Вода й гори непрохідні. Пагорби беруть 2 ходи.",
    ]),
    ("Війна", &[
        "Спершу оголосіть війну: Меню, 3. Візьміть загін і натисніть OK на ворогові.",
        "Зблизька він б'є у відповідь. Ліс і пагорби захищають.",
        "Місто здається, коли захист 0.",
        "У своїх містах військо лікується, а задалеко від них щоходу слабне: стежте за постачанням.",
    ]),
    ("Наука й торгівля", &[
        "Науку дають люди й Академії. Вона відкриває загони й будівлі.",
        "Торгуйте з тими, з ким немає війни, якщо шлях вільний: до 20 за хід із кожним. Союзники продають дешевше.",
        "Вивчивши Торгівлю, укладайте угоди: 5 одиниць що 5 ходів.",
    ]),
    ("Лад і довіра", &[
        "Війна, голод, лиха й порожня скарбниця псують спокій. За 12% місто бунтує: не будує, а дохід удвічі менший.",
        "Свято чи допомога коштує 20 золота, указ вашої держави 30.",
        "Нападете на союзника - це запам'ятають і можуть відмовити в союзі.",
    ]),
];
