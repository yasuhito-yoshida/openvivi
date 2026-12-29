pub(super) fn romaji_pattern(text: &str) -> String {
    let lower = text.to_lowercase();
    let mut rest = lower.as_str();
    let mut kana = String::new();
    const MAP: &str = "kya:きゃ kyu:きゅ kyo:きょ sha:しゃ shu:しゅ sho:しょ cha:ちゃ chu:ちゅ cho:ちょ nya:にゃ nyu:にゅ nyo:にょ hya:ひゃ hyu:ひゅ hyo:ひょ mya:みゃ myu:みゅ myo:みょ rya:りゃ ryu:りゅ ryo:りょ gya:ぎゃ gyu:ぎゅ gyo:ぎょ ja:じゃ ju:じゅ jo:じょ bya:びゃ byu:びゅ byo:びょ pya:ぴゃ pyu:ぴゅ pyo:ぴょ shi:し chi:ち tsu:つ ka:か ki:き ku:く ke:け ko:こ sa:さ si:し su:す se:せ so:そ ta:た ti:ち tu:つ te:て to:と na:な ni:に nu:ぬ ne:ね no:の ha:は hi:ひ hu:ふ fu:ふ he:へ ho:ほ ma:ま mi:み mu:む me:め mo:も ya:や yu:ゆ yo:よ ra:ら ri:り ru:る re:れ ro:ろ wa:わ wo:を ga:が gi:ぎ gu:ぐ ge:げ go:ご za:ざ zi:じ ji:じ zu:ず ze:ぜ zo:ぞ da:だ di:ぢ du:づ de:で do:ど ba:ば bi:び bu:ぶ be:べ bo:ぼ pa:ぱ pi:ぴ pu:ぷ pe:ぺ po:ぽ a:あ i:い u:う e:え o:お";
    while !rest.is_empty() {
        if rest.len() >= 2
            && rest.as_bytes()[0] == rest.as_bytes()[1]
            && rest.as_bytes()[0].is_ascii_alphabetic()
            && !b"aeioun".contains(&rest.as_bytes()[0])
        {
            kana.push('っ');
            rest = &rest[1..];
            continue;
        }
        if rest.starts_with('n')
            && (rest.len() == 1
                || rest
                    .as_bytes()
                    .get(1)
                    .is_some_and(|c| !b"aiueoy".contains(c)))
        {
            kana.push('ん');
            rest = if let Some(after) = rest.strip_prefix("nn") {
                after
            } else {
                rest.strip_prefix('n').unwrap()
            };
            continue;
        }
        if let Some((roman, k)) = MAP
            .split_whitespace()
            .filter_map(|s| s.split_once(':'))
            .find(|(r, _)| rest.starts_with(r))
        {
            kana.push_str(k);
            rest = &rest[roman.len()..];
        } else {
            let c = rest.chars().next().unwrap();
            kana.push(c);
            rest = &rest[c.len_utf8()..]
        }
    }
    let katakana = kana
        .chars()
        .map(|c| {
            if ('ぁ'..='ゖ').contains(&c) {
                char::from_u32(c as u32 + 0x60).unwrap()
            } else {
                c
            }
        })
        .collect::<String>();
    format!(
        "(?:{}|{}|{})",
        regex::escape(text),
        regex::escape(&kana),
        regex::escape(&katakana)
    )
}
