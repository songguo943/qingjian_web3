//! 自适应偏好（近期权重、附带候选选择记录、多码位 emoji 撤销、整句对已选词让位）测试。

use super::*;

/// 英文候选与它配的 emoji：词表里有 `python`（不用 smile / hello 这类 BIP-39 词表里的词：它们的选择记录要等连击断了才落盘），emoji 表里 `python` 配 🐍 🐉。
fn python_engine() -> Engine {
    let words = WordList::parse("python\npythons\n").unwrap();
    let table = EmojiTable::parse("python\t🐍 🐉\n").unwrap();
    engine()
        .with_english(words)
        .with_emoji(table)
        .with_learner(Box::new(CountingLearner(HashMap::new())))
}

fn pick_kind(engine: &mut Engine, input: &str, text: &str, kind: CandidateKind) {
    engine.set_input(input);
    let candidate = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == text && c.kind == kind)
        .unwrap_or_else(|| panic!("候选里没有 {kind:?} {text}"));
    engine.commit(&candidate);
}

#[test]
fn english_candidate_commit_records_a_choice_under_the_whole_input() {
    let mut engine = python_engine();
    pick_kind(&mut engine, "python", "python", CandidateKind::English);
    assert_eq!(engine.learner().choice_weight("python", "python"), 1);
}

#[test]
fn english_choice_keys_are_lowercase() {
    let words = WordList::parse("Python\n").unwrap();
    let mut engine = engine()
        .with_english(words)
        .with_learner(Box::new(CountingLearner(HashMap::new())));
    pick_kind(&mut engine, "python", "Python", CandidateKind::English);
    assert_eq!(engine.learner().choice_weight("python", "python"), 1);
    assert_eq!(engine.learner().choice_weight("python", "Python"), 0);
}

#[test]
fn emoji_commit_records_a_choice() {
    let mut engine = python_engine();
    pick_kind(&mut engine, "python", "🐍", CandidateKind::Emoji);
    assert_eq!(engine.learner().choice_weight("python", "🐍"), 1);
    assert_eq!(engine.learner().choice_weight("python", "🐉"), 0);
}

#[test]
fn raw_english_commit_counts_as_choosing_that_english_word() {
    let mut engine = engine().with_learner(Box::new(CountingLearner(HashMap::new())));
    engine.set_input("python");
    engine.query().unwrap();
    assert_eq!(engine.take_raw(), "python");
    assert_eq!(engine.learner().choice_weight("python", "python"), 1);
}

#[test]
fn undoing_an_emoji_commit_unrecords_it() {
    let mut engine = python_engine();
    pick_kind(&mut engine, "python", "🐍", CandidateKind::Emoji);
    assert_eq!(engine.learner().choice_weight("python", "🐍"), 1);
    // 一个字符的 emoji 退一格就整个删掉了；重打 python 选了英文词，刚才那次 emoji 不算
    engine.note_backspace();
    pick_kind(&mut engine, "python", "python", CandidateKind::English);
    assert_eq!(engine.learner().choice_weight("python", "🐍"), 0);
    assert_eq!(engine.learner().choice_weight("python", "python"), 1);
}

#[test]
fn private_input_records_no_extra_choices() {
    let mut engine = python_engine();
    engine.set_private(true);
    pick_kind(&mut engine, "python", "python", CandidateKind::English);
    engine.set_input("python");
    engine.query().unwrap();
    pick_kind(&mut engine, "python", "🐍", CandidateKind::Emoji);
    engine.set_private(false);
    assert_eq!(engine.learner().choice_weight("python", "python"), 0);
    assert_eq!(engine.learner().choice_weight("python", "🐍"), 0);
}

/// 选择次数与短期权重都由测试给定的桩：`you` 下 有 选过 150 次、又 选过 39 次。
struct PreferenceLearner {
    youlearned: bool,
}

impl PreferenceLearner {
    fn stats(&self, text: &str) -> ChoiceStats {
        match (text, self.youlearned) {
            ("有", _) => ChoiceStats {
                count: 150,
                recent: if self.youlearned { 1.2 } else { 0.0 },
                fresh: 0,
            },
            ("又", _) => ChoiceStats {
                count: 39,
                recent: if self.youlearned { 8.0 } else { 0.0 },
                fresh: 0,
            },
            _ => ChoiceStats::default(),
        }
    }
}

impl Learner for PreferenceLearner {
    fn record(&mut self, _candidate: &Candidate) {}

    fn weight(&self, _text: &str) -> u32 {
        0
    }

    fn choice_weight(&self, input: &str, text: &str) -> u32 {
        if input == "you" {
            self.stats(text).count
        } else {
            0
        }
    }

    fn choice_stats(&self, input: &str, text: &str) -> ChoiceStats {
        if input == "you" {
            self.stats(text)
        } else {
            ChoiceStats::default()
        }
    }
}

/// 又 的词库先验比 有 高，但选择次数 39 对 150 不到一半，在竞争圈外：次数硬优先，有 永远第一。
fn you_engine(recent_selections: bool) -> Engine {
    let dictionary = Dictionary::parse("有\tyou\t20000\n又\tyou\t100000\n").unwrap();
    Engine::new(dictionary).with_learner(Box::new(PreferenceLearner {
        youlearned: recent_selections,
    }))
}

fn first_chinese(engine: &mut Engine) -> String {
    engine.set_input("you");
    engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.kind == CandidateKind::Chinese)
        .unwrap()
        .text
}

#[test]
fn recent_selections_lift_a_word_in_ranking() {
    // 又 最近连着选了 8 次（短期权重 8.0）：有效次数 39 + 30 × 8 = 279；竞争圈以长期次数最高的 有（150）为基准，
    // 又 的 39 不到一半本来在圈外，279 进圈，圈内交给上下文，先验高的 又 排第一
    let mut engine = you_engine(true);
    assert_eq!(first_chinese(&mut engine), "又");
}

#[test]
fn stats_without_recency_rank_exactly_as_before() {
    let mut engine = you_engine(false);
    assert_eq!(first_chinese(&mut engine), "有");
}

#[test]
fn adaptive_off_ignores_recency() {
    let mut engine = you_engine(true);
    engine.set_adaptive_learning(false);
    assert_eq!(first_chinese(&mut engine), "有");
}

#[test]
fn multi_codepoint_emoji_undo_with_one_backspace() {
    // 屏幕上一个字：带 VS16 的心、ZWJ 家庭、肤色手势、国旗；退格一次删掉整个，不是按码位数
    let table = EmojiTable::parse("python\t❤️ 👍🏽\n").unwrap();
    let mut engine = engine()
        .with_english(WordList::parse("python\npythons\n").unwrap())
        .with_emoji(table)
        .with_learner(Box::new(CountingLearner(HashMap::new())));
    pick_kind(&mut engine, "python", "❤️", CandidateKind::Emoji);
    assert_eq!(engine.learner().choice_weight("python", "❤️"), 1);
    engine.note_backspace();
    pick_kind(&mut engine, "python", "pythons", CandidateKind::English);
    assert_eq!(
        engine.learner().choice_weight("python", "❤️"),
        0,
        "一次退格就删掉了整个 emoji，上屏它的那次选择该撤销"
    );
}

#[test]
fn screen_chars_counts_what_one_backspace_deletes() {
    use super::super::super::commit::screen_chars;
    assert_eq!(screen_chars("abc"), 3);
    assert_eq!(screen_chars("你好"), 2);
    assert_eq!(screen_chars("❤\u{fe0f}"), 1);
    assert_eq!(screen_chars("👨\u{200d}👩\u{200d}👧"), 1);
    assert_eq!(screen_chars("👍\u{1f3fd}"), 1);
    assert_eq!(screen_chars("\u{1f1e8}\u{1f1f3}"), 1);
    assert_eq!(screen_chars("\u{1f1e8}\u{1f1f3}\u{1f1fa}\u{1f1f8}"), 2);
    assert_eq!(screen_chars("1\u{fe0f}\u{20e3}"), 1);
}

#[test]
fn adaptive_learning_defaults_on_and_can_be_switched() {
    let mut engine = engine();
    assert!(engine.adaptive_learning());
    engine.set_adaptive_learning(false);
    assert!(!engine.adaptive_learning());
    engine.set_adaptive_learning(true);
    assert!(engine.adaptive_learning());
}

/// `youshuo` 下 又说 选过 `chosen` 次的桩；`fresh` 是其中自启用自适应学习以来的次数。
struct SpokenLearner {
    chosen: u32,
    fresh: u32,
}

impl Learner for SpokenLearner {
    fn record(&mut self, _candidate: &Candidate) {}

    fn weight(&self, _text: &str) -> u32 {
        0
    }

    fn choice_weight(&self, input: &str, text: &str) -> u32 {
        if input == "youshuo" && text == "又说" {
            self.chosen
        } else {
            0
        }
    }

    fn choice_stats(&self, input: &str, text: &str) -> ChoiceStats {
        if input == "youshuo" && text == "又说" {
            ChoiceStats {
                count: self.chosen,
                recent: 0.0,
                fresh: self.fresh,
            }
        } else {
            ChoiceStats::default()
        }
    }
}

const YOUSHUO: &str = "有\tyou\t100000\n说\tshuo\t100000\n又说\tyou shuo\t100\n";

fn youshuo(chosen: u32, fresh: u32) -> Vec<(String, CandidateKind)> {
    let mut engine = Engine::new(Dictionary::parse(YOUSHUO).unwrap())
        .with_learner(Box::new(SpokenLearner { chosen, fresh }));
    engine.set_input("youshuo");
    engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| (c.text, c.kind))
        .collect()
}

#[test]
fn sentence_stays_first_when_the_word_was_never_chosen() {
    let items = youshuo(0, 0);
    assert_eq!(
        items[0],
        ("有说".to_owned(), CandidateKind::Sentence),
        "{items:?}"
    );
}

#[test]
fn sentence_yields_to_a_word_the_user_has_chosen() {
    let items = youshuo(4, 4);
    assert_eq!(items[0].0, "又说", "{items:?}");
    assert_eq!(
        items[1],
        ("有说".to_owned(), CandidateKind::Sentence),
        "{items:?}"
    );
}

#[test]
fn sentence_yields_only_when_adaptive_is_on() {
    let mut engine =
        Engine::new(Dictionary::parse(YOUSHUO).unwrap()).with_learner(Box::new(SpokenLearner {
            chosen: 4,
            fresh: 4,
        }));
    engine.set_adaptive_learning(false);
    engine.set_input("youshuo");
    let items = engine.query().unwrap().candidates.items;
    assert_eq!(items[0].kind, CandidateKind::Sentence, "{items:?}");
}

#[test]
fn sentence_stays_first_for_a_word_chosen_only_before_adaptive_learning() {
    // 升级前选过 4 次（count 有、fresh 没有）：升级当天候选顺序不变，整句还在最前面
    let items = youshuo(4, 0);
    assert_eq!(
        items[0],
        ("有说".to_owned(), CandidateKind::Sentence),
        "{items:?}"
    );
}
