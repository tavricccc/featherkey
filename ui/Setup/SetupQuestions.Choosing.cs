using Shanjie_UI.ViewModels;
namespace Shanjie_UI.Setup;

/// The chapter about the candidate list, learning and the words to choose from.
internal sealed partial class SetupQuestions
{
    IEnumerable<SetupQuestion> Choosing()
    {
        yield return new SetupQuestion
        {
            Key = "learning",
            Chapter = SetupChapter.Choosing,
            Quick = true,
            Topic = "記住我選的字",
            Title = () => "要記住你選的字嗎？",
            Lead = () => "記下來的只存在這台電腦。",
            Options = () => ["記住", "不記"],
            Describe = i => i == 0 ? "你改選過的字，下次遇到同樣的前文會優先出現。" : "每次都照內建的順序，不記你選過什麼。",
            Read = () => draft.Learning ? 0 : 1,
            Write = index => draft.Learning = index == 0,
            Script = () => QuickSetupDemos.Learning(draft.Learning, draft.WindowsInteraction),
        };
        yield return new SetupQuestion
        {
            Key = "panel",
            Chapter = SetupChapter.Choosing,
            Topic = "組字面板",
            Title = () => "要顯示組字面板嗎？",
            Lead = () => "組字面板會在選字清單的位置多顯示一條整句。",
            Options = () => ["關閉", "開啟"],
            Describe = i => i == 0 ? "字就打在 App 裡，畫面最乾淨。" : "游標移進句子時，會標出游標所在的字；游標在句尾時不標。",
            Read = () => draft.PanelShown ? 1 : 0,
            Write = index => draft.PanelChoice = index == 1,
            Enabled = () => !draft.PanelForced,
            Note = () => draft.PanelForced ? $"{SettingsViewModel.RawKeyMixingName}要靠它提示注音，所以固定開啟；換回其他混打方式就恢復你原本的選擇。" : null,
            Script = () => QuickSetupDemos.Panel(draft.PanelShown, draft.WindowsInteraction),
        };
        yield return new SetupQuestion
        {
            Key = "layout",
            Chapter = SetupChapter.Choosing,
            Topic = "候選字排列",
            Title = () => "候選字要怎麼排？",
            Lead = () => "方向鍵也跟著排列的方向走。",
            Options = () => ["由上往下", "由左到右"],
            Describe = i => i == 0 ? "一行一個，用 ↑ ↓ 移動。" : "排成一列，用 ← → 移動。",
            Read = () => draft.Horizontal ? 1 : 0,
            Write = index => draft.Horizontal = index == 1,
            Script = () => QuickSetupDemos.Layout(draft.Horizontal, draft.WindowsInteraction, draft.Keyboard),
        };
        // They follow a word chosen inside a composition (`present_candidates`), which these never leave.
        if (!draft.ListStaysOpen && draft.Output != OutputChoice.Zhuyin) yield return new SetupQuestion
        {
            Key = "associations",
            Chapter = SetupChapter.Choosing,
            Topic = "聯想詞",
            Title = () => "要提示後面的詞嗎？",
            Lead = () => "用數字鍵或滑鼠選字之後，列出常接在後面的詞。",
            Options = () => ["提示", "不提示"],
            Describe = i => i == 0 ? "按 Shift＋數字或用滑鼠選，直接接在後面。" : "選好字就繼續打，畫面比較安靜。",
            Read = () => draft.Associations ? 0 : 1,
            Write = index => draft.Associations = index == 0,
            Script = () => QuickSetupDemos.Associations(draft.Associations, draft.WindowsInteraction, draft.Horizontal),
        };
        // Continuous pinyin already accepts these sounds, whatever the switches say.
        if (draft.Keyboard != 6) yield return Fuzzy();
        yield return WordPacks();
    }
    SetupQuestion Fuzzy()
    {
        FuzzyChoice[] choices = [FuzzyChoice.None, FuzzyChoice.Nasal, FuzzyChoice.Retroflex, FuzzyChoice.Both];
        if (draft.OwnFuzzy) choices = [.. choices, FuzzyChoice.Own];
        bool zhuyin = draft.IsZhuyin;
        return new SetupQuestion
        {
            Key = "fuzzy",
            Chapter = SetupChapter.Choosing,
            Topic = "模糊音",
            Title = () => "有沒有容易搞混的音？",
            Lead = () => "打成另一個音，也會把對的字找出來。",
            Options = () => choices.Select(c => c switch { FuzzyChoice.None => "不用", FuzzyChoice.Nasal => zhuyin ? "ㄣ 和 ㄥ" : "n 和 ng", FuzzyChoice.Retroflex => zhuyin ? "ㄓㄔㄕ 和 ㄗㄘㄙ" : "zh ch sh 和 z c s", FuzzyChoice.Both => "都要", _ => "維持現在的" }).ToArray(),
            Describe = i => choices[i] switch
            {
                FuzzyChoice.None => "照你打的音找字。",
                FuzzyChoice.Nasal => zhuyin ? "例如把「朋」打成 ㄆㄣˊ。" : "例如把「朋」打成 pen。",
                FuzzyChoice.Retroflex => zhuyin ? "例如把「師」打成 ㄙ。" : "例如把「吃」打成 ci。",
                FuzzyChoice.Both => "上面兩組都放寬。",
                _ => "你分別開關過其中幾組，照原樣保留。",
            },
            Read = () => Array.IndexOf(choices, draft.Fuzzy),
            Write = index => draft.Fuzzy = choices[index],
            Script = () => draft.Fuzzy == FuzzyChoice.Own ? QuickSetupDemos.Unchanged("維持你現在的模糊音") : QuickSetupDemos.Fuzzy(draft.Fuzzy, draft.IsShuangpin),
        };
    }
    SetupQuestion WordPacks()
    {
        PackChoice[] packs = draft.OwnPacks ? [PackChoice.All, PackChoice.None, PackChoice.Own] : [PackChoice.All, PackChoice.None];
        return new SetupQuestion
        {
            Key = "packs",
            Chapter = SetupChapter.Choosing,
            Topic = "詞包",
            Title = () => "要打開專門的詞包嗎？",
            Lead = () => "動漫遊戲、資訊、美妝、迷因、台詞、醫學和法律，一共七包。",
            Options = () => packs.Select(p => p switch { PackChoice.All => "全部打開", PackChoice.None => "全部關閉", _ => "維持現在的" }).ToArray(),
            Describe = i => packs[i] switch { PackChoice.All => "專門的詞也能一次打對。", PackChoice.None => "只用一般的詞庫。", _ => "你分別開關過其中幾包，照原樣保留。" },
            Note = () => "設定裡可以逐包開關。",
            Read = () => Array.IndexOf(packs, draft.PackUse),
            Write = index => draft.PackUse = packs[index],
            Script = () => draft.PackUse == PackChoice.Own ? QuickSetupDemos.Unchanged("維持你現在的詞包") : QuickSetupDemos.WordPack(draft.PackUse == PackChoice.All, draft.Keyboard),
        };
    }
}
