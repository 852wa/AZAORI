//! 深い式・大きな値でも、処理系が落ちずにエラーを返すこと（上限の確認）。
//! テストのスレッドは CLI・WASM と同じ 64MB のスタックで動く（.cargo/config.toml の RUST_MIN_STACK）。
use azaori::{analysis, expand, interpreter::Interpreter, parser, readings};

fn everything(source: &str) -> Result<Vec<String>, String> {
    let program = parser::parse(source).map_err(|e| e.message)?;
    readings::read_program(&program);
    readings::read_program_marked(&program);
    expand::expand_program(&program);
    analysis::analyze_program(&program);
    let mut interpreter = Interpreter::default();
    interpreter.trace = Some(Default::default());
    interpreter
        .run(&program)
        .map(|rows| {
            rows.iter()
                .map(|(_, a)| azaori::values::format_value(a))
                .collect()
        })
        .map_err(|e| e.message)
}

#[test]
fn deep_parentheses_are_an_error_not_a_crash() {
    let deep = format!("{}1{}", "（".repeat(10_000), "）".repeat(10_000));
    assert!(everything(&deep)
        .unwrap_err()
        .contains("入れ子が深すぎます"));
    let ok = format!("{}1{} 足 1", "（".repeat(100), "）".repeat(100));
    assert_eq!(everything(&ok).unwrap(), ["2"]);
    let anon = format!("1 {}足 1{}", "各（".repeat(10_000), "）".repeat(10_000));
    assert!(everything(&anon)
        .unwrap_err()
        .contains("入れ子が深すぎます"));
    let signs = format!("1 足 {}1", "-".repeat(5_000));
    assert!(everything(&signs).is_err());
}

#[test]
fn long_symbol_chains_are_limited() {
    let chain = |n: usize| format!("{} 足 0", vec!["1"; n + 1].join(" + "));
    assert_eq!(everything(&chain(1000)).unwrap(), ["1001"]);
    assert!(everything(&chain(1001))
        .unwrap_err()
        .contains("記号の計算が多すぎます"));
    let power = format!("{}1", "1 ^ ".repeat(999));
    assert_eq!(everything(&power).unwrap(), ["1"]);
    // 入れ子の上限と記号の上限を合わせた、いちばん深い式
    let mut worst = String::from("1");
    for _ in 0..99 {
        worst = format!("（{worst} + 1）");
    }
    let worst = format!("{worst}{} 足 0", " + 1".repeat(900));
    assert_eq!(everything(&worst).unwrap(), ["1000"]);
}

fn fails(source: &str, expected: &str) {
    let error = everything(source).unwrap_err();
    assert!(error.contains(expected), "{source}: {error}");
}

#[test]
fn collected_results_are_limited_while_they_are_made() {
    // どれも、1つずつは上限の中でも、集めると数ギガバイトになる（作り終わってから確かめるのでは遅い）
    for source in [
        "1000 連 足 （1000000 連 包） 個",
        "（1 1000000 列 1000 2） 総連 個",
        "（1 列 1000） 内足連 （1000000 列 1000） 個",
        "（1000000 連 包） 選 1000",
        "【a】は （1000000 連 包） 列 20",
    ] {
        fails(source, "要素が多すぎます（入れ子の中まで数えて");
    }
    let long = "b".repeat(90_000);
    fails(
        &format!("（「aaaaaaaaaa」 包 列 1000） 換 「a」 「{long}」 個"),
        "要素が多すぎます（入れ子の中まで数えて",
    );
    assert_eq!(everything("5 連 足 （2 連 包） 個").unwrap(), ["5"]);
}

#[test]
fn folds_that_nest_deeper_each_time_are_limited() {
    fails("100000 連 各（列 1） 総別", "入れ子が深すぎます");
    fails("100000 連 各（列 1） 累別", "入れ子が深すぎます");
    assert_eq!(everything("3 連 各（列 1） 総別").unwrap(), ["（（1））"]);
}

#[test]
fn shapes_with_zero_are_limited_too() {
    fails("1 列 1000000000000 0 初", "要素が多すぎます");
    fails(
        "1 列 1000000000000000000000000000000 0 形",
        "要素が多すぎます（約31桁の数の個数）",
    );
    assert_eq!(everything("1 列 3 0 初").unwrap(), ["1 0 0"]);
}

#[test]
fn one_very_long_cell_does_not_pad_the_whole_table() {
    let source = "【長】は 1 列 900000 組 「」\n（0 列 20000 2） 替 （1 1 結 （【長】 包）） 形\n（0 列 20000 2） 替 （1 1 結 （【長】 包））";
    let shown = everything(source).unwrap();
    assert_eq!(shown[0], "20000 2");
    assert!(shown[1].len() < 2_000_000);
}

#[test]
fn nested_subjects_do_not_double_the_readings_and_expansion() {
    // 主語を書き直すたびに倍になると、25段ほどでメモリを使い切る（（）は100段まで書ける）
    let nest = |depth: usize| {
        (0..depth).fold(String::from("1 足 1"), |inner, _| {
            format!("（{inner}） 足 個")
        })
    };
    assert_eq!(everything(&nest(99)).unwrap(), ["101"]);
    let mut anonymous = String::from("これ 足 1");
    for _ in 0..99 {
        anonymous = format!("（{anonymous}） 足 個");
    }
    assert_eq!(
        everything(&format!("【f】とは {anonymous}\n1 【f】")).unwrap(),
        ["101"]
    );
    // 書き出すと（）が1段増えるので、上限より少し浅い式で確かめる
    let program = parser::parse(&nest(90)).unwrap();
    let plain = readings::read_program(&program);
    let marked = readings::read_program_marked(&program);
    assert_eq!(plain[0].1, readings::strip_marks(&marked[0].1));
    // 展開は、とても長くなっても同じ結果になるプログラムのまま
    let expanded = expand::expand_program(&program);
    assert_eq!(everything(&expanded[0].1).unwrap(), ["92"]);
}
