#include "engine.h"
#include "key_policy.h"
#include "special_input.h"
#include "pinyin_input.h"
#include "associated_candidates.h"
#include "rust_bridge.h"
#include <cassert>
#include <fstream>
#include <iostream>
#include <algorithm>

extern "C" bool sj_clear_learning();

int wmain(int argc,wchar_t** argv) {
    assert(argc == 2);
    Preferences preferences;
    shanjie::Snapshot frame; frame.candidates = {L"你",L"妳"}; frame.selected = 0;
    ShanjieKey down{}; down.kind = 10;
    assert(shanjie::windowsKey(down,frame,preferences).kind == 8);
    ShanjieKey tab{}; tab.kind = 13;
    assert(shanjie::windowsKey(tab,frame,preferences).kind == 8);
    frame.prediction = true; frame.selected = -1; assert(shanjie::windowsKey(tab,frame,preferences).kind == 13);
    frame.prediction = false; frame.selected = 0;
    SpecialInput special;
    ShanjieKey key{}; key.kind = 1; key.ch = '`';
    assert(special.starts(key,preferences)); special.key(key,preferences);
    key.ch = 'u'; special.key(key,preferences);
    for (auto ch : "1f600") { key.ch = ch; special.key(key,preferences); }
    key.kind = 2;
    assert(special.key(key,preferences).commit == L"\U0001f600");
    preferences.backquoteSymbols = true; key.kind = 1; key.ch = '`'; special.key(key,preferences); key.ch = ',';
    // Backquote punctuation stays editable; Unicode and the symbol grid commit directly.
    auto punctuation=special.key(key,preferences);
    assert(punctuation.preedit == L"，" && punctuation.commit.empty());
    key.ch = ','; key.modifiers = 6; special.key(key,preferences); key.modifiers = 0; key.kind = 10;
    assert(special.key(key,preferences).selected == 1);
    assert(special.pick(1).commit == L"。");
    preferences.symbolKeyboard = false; key.kind = 1; key.ch = ','; key.modifiers = 6;
    assert(!special.starts(key,preferences)); preferences.symbolKeyboard = true;
    key.ch = '['; key.modifiers = 2; assert(shanjie::windowsPunctuation(key)); assert(shanjie::windowsPunctuationText(key) == L"「");
    key.modifiers = 3; assert(shanjie::windowsPunctuationText(key) == L"『");
    key.ch = '1'; key.modifiers = 2; assert(!shanjie::windowsPunctuation(key));
    shanjie::Engine first,second;
    assert(first.open(argv[1],0,0,true,true)); assert(second.open(argv[1],0,0,true,true));
    // Current upstream deliberately ignores single-character learns under a
    // one-character context. Use two-character keys to test persisted learning.
    first.context(L"我們"); second.context(L"他們");
    auto alternateHan=[](const auto& word,const auto& original) {
        return word!=original&&!word.empty()&&std::all_of(word.begin(),word.end(),[](wchar_t ch){return (ch>=0x3400&&ch<=0x9fff)||(ch>=0xf900&&ch<=0xfaff);});
    };
    auto learn = [&](shanjie::Engine& engine,const char* reading) {
        shanjie::Snapshot out; ShanjieKey k{}; k.kind = 1;
        for (auto ch : std::string(reading)) { k.ch = ch; assert(engine.key(k,out)); }
        auto original=out.preedit;
        k.kind = 10; assert(engine.key(k,out)); assert(out.candidates.size() > 1);
        // Bopomofo/raw-text candidates intentionally do not train the learner.
        auto selected = std::find_if(out.candidates.begin(),out.candidates.end(),[&](const auto& word) { return alternateHan(word,original); });
        assert(selected != out.candidates.end());
        auto expected=*selected;
        assert(engine.pick((unsigned)(selected - out.candidates.begin()),out)); k.kind = 3; assert(engine.key(k,out));
        assert(out.commit==expected);
    };
    learn(first,"su3"); learn(second,"cl3");
    wchar_t local[32768]; GetEnvironmentVariableW(L"LOCALAPPDATA",local,32768);
    auto path = std::filesystem::path(local) / L"Featherkey" / L"learning.tsv";
    std::ifstream input(path); std::string text((std::istreambuf_iterator<char>(input)),{});
    input.close();
    assert(text.find("ㄋㄧˇ") != std::string::npos); assert(text.find("ㄏㄠˇ") != std::string::npos);
    shanjie::Snapshot pending; key.kind = 1; key.modifiers = 0;
    for (auto ch : std::string("su3")) { key.ch = ch; assert(first.key(key,pending)); }
    auto originalPending=pending.preedit;
    key.kind = 10; assert(first.key(key,pending));
    auto different = std::find_if(pending.candidates.begin(),pending.candidates.end(),[&](const auto& word) { return alternateHan(word,originalPending); });
    assert(different != pending.candidates.end()); assert(first.pick((unsigned)(different - pending.candidates.begin()),pending));
    std::ofstream(path.parent_path() / L"learning.epoch") << "cleared";
    auto archive=path.parent_path()/L".deleted_files"; std::filesystem::create_directory(archive);
    std::filesystem::rename(path,archive/L"learning-before-clear.tsv");
    shanjie::Snapshot clearOutput; key.kind = 3; assert(first.key(key,clearOutput)); assert(!clearOutput.commit.empty()); assert(!std::filesystem::exists(path));
    shanjie::Snapshot suggestions; assert(first.associate(L"你",suggestions)); assert(!suggestions.candidates.empty());
    AssociatedCandidates associated; associated.open(suggestions); key.kind = 1; key.ch = '1'; key.modifiers = 1;
    assert(associated.handles(key)); assert(!associated.key(key).commit.empty());
    shanjie::Snapshot composing; composing.preedit = L"你"; composing.cursor = 1;
    associated.open(suggestions,composing);
    assert(associated.view().preedit == L"你");
    key.kind = 3; key.modifiers = 0; assert(!associated.handles(key));
    key.kind = 6; assert(associated.key(key).preedit == L"你"); assert(!associated.active());
    auto dictionary = std::filesystem::path(local) / L"Featherkey" / L"dictionary.tsv";
    std::ofstream(dictionary) << "ㄋㄧˇ-ㄏㄠˇ\t妳郝\t-0.01\n";
    shanjie::Engine personal; assert(personal.open(argv[1],0,0,true));
    shanjie::Snapshot out; key.kind = 1; key.modifiers = 0;
    for (auto ch : std::string("su3cl3")) { key.ch = ch; assert(personal.key(key,out)); }
    key.kind = 11; assert(personal.key(key,out)); key.kind = 10; assert(personal.key(key,out));
    assert(std::find(out.candidates.begin(),out.candidates.end(),L"妳郝") != out.candidates.end());
    assert(personal.commitReading(out)); assert(out.commit == L"ㄋㄧˇㄏㄠˇ");
    auto pinyinCheck = [&](bool taiwan,const std::string& typing) {
        shanjie::Engine engine; assert(engine.open(argv[1],0)); PinyinInput pinyin; assert(pinyin.load(argv[1],taiwan));
        shanjie::Snapshot current, next; ShanjieKey k{}; k.kind = 1;
        for (auto ch : typing) { k.ch = ch; assert(pinyin.key(k,engine,current,next,true)); current = next; }
        k.kind = 3; assert(pinyin.key(k,engine,current,next,true)); assert(next.commit == L"注音");
    };
    pinyinCheck(false,"zhu4yin1"); pinyinCheck(false,"zhuyin"); pinyinCheck(true,"jhu4yin1");
    {
        shanjie::Engine engine; assert(engine.open(argv[1],0)); PinyinInput pinyin; assert(pinyin.load(argv[1],false));
        key.kind = 1; key.modifiers = 0;
        for (auto ch : std::string("zhuyin")) { key.ch = ch; assert(pinyin.key(key,engine,{},out,true,true)); }
        key.kind = 2; assert(pinyin.key(key,engine,{},out,true,true)); assert(out.preedit == L"注音");
    }
    {
        shanjie::Engine engine; assert(engine.open(argv[1],0,0,true));
        assert(engine.inputOptions(false,false,false)); key.kind = 1; key.modifiers = 0; key.ch = '3';
        assert(engine.key(key,out)); assert(out.handled && out.preedit == L"3" && out.commit.empty()); // IME inserts the original digit reliably.
        assert(engine.reset(true,out));
        key.ch = 's'; assert(engine.key(key,out)); assert(out.candidates.empty());
        assert(engine.prediction(true,out)); assert(out.prediction && out.selected == -1 && !out.candidates.empty());
        assert(engine.key(tab,out)); assert(out.prediction && out.selected == 0 && !out.columns);
        assert(engine.prediction(false,out)); assert(out.candidates.empty() && !out.prediction && out.preedit == L"ㄋ");
        assert(engine.reset(true,out)); assert(engine.inputOptions(true,true,true)); key.ch = '3';
        assert(engine.key(key,out)); assert(out.preedit == L"ˇ"); assert(engine.reset(true,out));
        key.ch = 's'; assert(engine.key(key,out)); key.ch = 'u'; assert(engine.key(key,out)); key.ch = '3'; assert(engine.key(key,out));
        assert(engine.cycleCandidate(out)); auto cycled = out.preedit; assert(cycled != L"你" && out.candidates.empty() && out.cursor == 1);
        assert(engine.cycleCandidate(out)); assert(out.preedit != cycled && out.candidates.empty() && out.cursor == 1);
        assert(engine.reset(true,out)); key.ch = 's'; assert(engine.key(key,out)); key.ch = 'u'; assert(engine.key(key,out)); key.ch = '3'; assert(engine.key(key,out));
        assert(engine.punctuation(L"「",out)); assert(out.preedit == L"你「" && out.commit.empty());
        // Zhuyin order: final before initial (0d4) must reach the same syllable as d04 (看).
        for (auto keys : {std::string("d04"), std::string("0d4")}) {
            assert(engine.reset(true,out));
            for (auto ch : keys) { key.ch = ch; assert(engine.key(key,out)); }
            assert(out.preedit == L"看");
        }
        // Per-key switches: plain [ alone must not also turn \ into 、.
        assert(engine.reset(true,out)); assert(sj_engine_options(engine.native(),1u<<14));
        key.ch = '['; assert(engine.key(key,out)); assert(out.handled && out.preedit == L"「");
        key.ch = '\\'; assert(engine.key(key,out)); assert(out.preedit.find(L"、") == std::wstring::npos);
    }
    auto modelRoot = std::filesystem::path(argv[1]) / L"models";
    {
        shanjie::Engine engine; assert(engine.open(argv[1],0));
        assert(engine.smartInput(1,out));
        auto type = [&](const char* keys) {
            ShanjieKey k{}; k.kind = 1;
            for (auto ch : std::string(keys)) { k.ch = ch; assert(engine.key(k,out)); }
        };
        // The second hint item transports original keys; neither item is selectable.
        type("gj"); assert(out.preedit == L"gj" && out.readingHint && out.selected == -1 && out.candidates == (std::vector<std::wstring>{L"ㄕㄨ",L"gj"}));
        assert(!engine.pick(0,out));
        ShanjieKey enter{}; enter.kind = 3; assert(engine.key(enter,out)); assert(out.commit == L"gj");
        type("su"); assert(out.preedit == L"su" && out.readingHint); type("3"); assert(out.preedit == L"你" && !out.readingHint);
        ShanjieKey space{}; space.kind = 2;
        assert(engine.reset(true,out)); type("callsu3"); assert(out.preedit == L"call你");
        assert(engine.reset(true,out)); type("hello"); assert(engine.key(space,out)); assert(out.preedit == L"hello ");
        type("world"); assert(engine.key(enter,out)); assert(out.commit == L"hello world");
        type("hello123"); assert(engine.key(enter,out)); assert(out.commit == L"hello123");
        type("hello,su3"); assert(engine.key(enter,out)); assert(out.commit == L"hello,你");
        assert(engine.reset(true,out)); assert(engine.smartInput(0,out)); type("sc"); assert(out.candidates.empty());
        std::cout << "PASS: raw English preview, non-selectable Zhuyin hint, tone conversion, mixed words and switch off\n";
    }
    // Reuse the converter's loader through the native adapter with an isolated data root.
    auto wrongData = std::filesystem::path(local) / L"wrong-data";
    std::filesystem::create_directory(wrongData);
    for (auto& file : std::filesystem::directory_iterator(argv[1])) if (file.is_regular_file()) std::filesystem::create_hard_link(file.path(),wrongData / file.path().filename());
    auto wrongModel = wrongData / L"models/builtin"; std::filesystem::create_directories(wrongModel);
    std::filesystem::create_hard_link(modelRoot / L"builtin/bigram.winmap",wrongModel / L"bigram.winmap");
    shanjie::Engine wrong; assert(!wrong.open(wrongData,0,0,true));
    std::ofstream(wrongModel / L"classes.sjc") << "wrong class pairing";
    assert(!wrong.open(wrongData,0,0,true));
    std::filesystem::copy_file(modelRoot / L"builtin/classes.sjc",wrongModel / L"classes.sjc",std::filesystem::copy_options::overwrite_existing);
    // The release snapshot is read-only and copy_file keeps that attribute; the next rewrite must land.
    std::filesystem::permissions(wrongModel / L"classes.sjc",std::filesystem::perms::owner_write,std::filesystem::perm_options::add);
    assert(wrong.open(wrongData,0,0,true));
    std::ofstream(wrongModel / L"classes.sjc") << "changed after cache warmup";
    shanjie::Engine invalidCached; assert(!invalidCached.open(wrongData,0,0,true));
    std::filesystem::copy_file(modelRoot / L"builtin/classes.sjc",wrongModel / L"classes.sjc",std::filesystem::copy_options::overwrite_existing);
    assert(invalidCached.open(wrongData,0,0,true));
    {
        shanjie::Engine engine;
        shanjie::Snapshot candidate;
        assert(engine.open(argv[1], 0, 0, true, true));
        assert(sj_engine_options(engine.native(), (1u << 21) | (1u << 27) | (1u << 28) | (1u << 29) | (1u << 30)));
        assert(engine.smartInput(1, candidate));
        const auto press = [&](unsigned kind, unsigned ch = 0) { assert(engine.key({kind, ch, 0}, candidate)); };
        const auto openReading = [&](bool confirmed = false) {
            engine.context(L"");
            for (unsigned char ch : std::string("m06ru04")) { press(1, ch); }
            assert(candidate.preedit == (confirmed ? L"原鍵" : L"元件"));
            press(11);
            press(10);
            if (confirmed) {
                assert(candidate.candidates.size() >= 2 && candidate.candidates[0] == L"原鍵" && candidate.candidates[1] == L"元件");
            } else {
                assert(!candidate.candidates.empty() && candidate.candidates.front() == L"元件");
            }
        };
        const auto highlight = [&](const wchar_t* word) {
            const auto found = std::find(candidate.candidates.begin(), candidate.candidates.end(), word);
            assert(found != candidate.candidates.end());
            for (auto index = found - candidate.candidates.begin(); index > 0; --index) { press(8); }
            assert(candidate.selected >= 0 && candidate.candidates[candidate.selected - candidate.first] == word);
        };
        const auto correct = [&] {
            highlight(L"原");
            press(3);
            press(10);
            highlight(L"鍵");
            press(3);
            assert(candidate.preedit == L"原鍵" && candidate.commit.empty());
        };
        openReading();
        correct();
        assert(engine.reset(true, candidate));
        for (int count = 0; count < 3; ++count) {
            openReading();
            assert(std::find(candidate.candidates.begin(), candidate.candidates.end(), L"原鍵") == candidate.candidates.end());
            correct();
            press(12);
            press(3);
            assert(candidate.commit == L"原鍵" && candidate.preedit.empty());
            press(3);
            assert(candidate.commit.empty());
        }
        openReading(true);
        highlight(L"原鍵");
        assert(engine.key({4, 0, 8}, candidate));
        assert(std::find(candidate.candidates.begin(), candidate.candidates.end(), L"原鍵") == candidate.candidates.end());
        std::cout << "PASS: three Enter submissions add a candidate, duplicate Enter, cancel and forget\n";
    }
    // Exercise both untouched first-character learning and the Windows auto-submit after each pick.
    assert(GetEnvironmentVariableW(L"SHANJIE_TEST_PROFILE", nullptr, 0));
    assert(GetEnvironmentVariableW(L"SHANJIE_CORE_LOCAL", nullptr, 0));
    for (bool seedExisting : {false, true}) {
        assert(sj_clear_learning());
        shanjie::Engine engine;
        shanjie::Snapshot candidate;
        assert(engine.open(argv[1], 0, 0, true, true));
        assert(sj_engine_options(engine.native(), (1u << 21) | (1u << 27)));
        assert(engine.smartInput(1, candidate));
        const auto press = [&](unsigned kind, unsigned ch = 0) { assert(engine.key({kind, ch, 0}, candidate)); };
        const auto typePhrase = [&] {
            assert(engine.reset(true, candidate));
            engine.context(L"");
            for (unsigned char ch : std::string("m06ru04cjp4283")) { press(1, ch); }
        };
        const auto openAt = [&](unsigned offset) {
            press(11);
            for (unsigned i = 0; i < offset; ++i) { press(8); }
            press(10);
            assert(!candidate.candidates.empty());
        };
        const auto offers = [&](const wchar_t* word) {
            return std::find(candidate.candidates.begin(), candidate.candidates.end(), word) != candidate.candidates.end();
        };
        const auto pick = [&](unsigned offset, const wchar_t* word) {
            openAt(offset);
            assert(offers(word));
            const auto index = std::find(candidate.candidates.begin(), candidate.candidates.end(), word) - candidate.candidates.begin();
            for (auto i = index; i > 0; --i) { press(8); }
            press(3);
        };
        if (seedExisting) {
            typePhrase();
            pick(0, L"原件");
            press(12);
            press(3);
            assert(candidate.commit == L"原件混打");
        }
        std::wstring first;
        for (unsigned i = 0; i < 3; ++i) {
            typePhrase();
            if (i == 0) { assert(candidate.preedit == (seedExisting ? L"原件混打" : L"元件混打")); }
            const bool correctFirst = candidate.preedit.starts_with(L"元");
            openAt(0);
            first = candidate.candidates.front();
            assert(!offers(L"原鍵") && !offers(L"原鍵混打"));
            press(6);
            std::wstring sent;
            if (correctFirst) {
                pick(0, L"原");
                press(3);
                sent = candidate.commit;
            }
            pick(correctFirst ? 0 : 1, L"鍵");
            press(3);
            sent += candidate.commit;
            assert(!candidate.preedit.empty());
            press(12);
            press(3);
            assert(sent + candidate.commit == L"原鍵混打" && candidate.preedit.empty());
        }
        typePhrase();
        assert(candidate.preedit == L"原鍵混打");
        openAt(0);
        assert(candidate.candidates.size() >= 2 && candidate.candidates[0] == L"原鍵混打" && candidate.candidates[1] == first && offers(L"原鍵"));
        press(3);
        assert(candidate.preedit == L"原鍵混打");
        press(3);
        assert(candidate.commit == L"原鍵混打" && candidate.preedit.empty());
        const auto typeForPrediction = [&](const char* keys) {
            assert(engine.reset(true, candidate));
            assert(engine.prediction(true, candidate));
            engine.context(L"");
            for (unsigned char ch : std::string(keys)) { press(1, ch); }
        };
        const auto expectPrediction = [&](const char* keys, const wchar_t* expected) {
            typeForPrediction(keys);
            if (candidate.candidates.empty() || candidate.candidates.front() != expected) {
                std::cerr << "Prediction for " << keys << " should start with " << shanjie::utf8(expected) << '\n';
            }
            assert(candidate.prediction && !candidate.readingHint &&
                !candidate.candidates.empty() && candidate.candidates.front() == expected);
        };
        const auto predict = [&](const char* keys, const wchar_t* expected) {
            expectPrediction(keys, expected);
            press(13);
            assert(candidate.selected == 0);
            press(3);
            assert(candidate.preedit == expected && candidate.commit.empty());
            press(3);
            assert(candidate.commit == expected && candidate.preedit.empty());
        };
        predict("m06ru04", L"原鍵");
        predict("m06ru04cjp4283", L"原鍵混打");
        predict("m06", L"原鍵"); // After the first complete syllable.
        predict("m06ru0", L"原鍵"); // The raw-key preview still shows an unfinished syllable.
        predict("m06ru04cjp428", L"原鍵混打");
        expectPrediction("m06ru0", L"原鍵");
        assert(engine.pick(0, candidate));
        assert(candidate.preedit == L"原鍵" && candidate.commit.empty());
        press(3);
        assert(candidate.commit == L"原鍵");
        typeForPrediction("m06ru03"); // A different completed tone.
        assert(!offers(L"原鍵") && !offers(L"原鍵混打"));
    }
    // An ordinary learned word remains a prediction when it is already the displayed composition.
    assert(sj_clear_learning());
    {
        shanjie::Engine engine;
        shanjie::Snapshot row;
        assert(engine.open(argv[1], 0, 0, true, true, L"dictionary.tsv", true));
        assert(sj_engine_options(engine.native(), (1u << 21) | (1u << 27)));
        assert(engine.smartInput(1, row));
        const auto typeMaple = [&] {
            engine.context(L"");
            for (unsigned char key : std::string("z/ 5 ej3")) {
                assert(engine.key({key == ' ' ? 2u : 1u, key == ' ' ? 0u : key, 0}, row));
            }
            assert(row.prediction && !row.readingHint);
        };
        const auto pickFirst = [&] {
            assert(engine.key({13, 0, 0}, row));
            assert(row.selected == 0 && row.candidates.front() == L"楓之谷");
            assert(engine.key({3, 0, 0}, row));
            assert(row.preedit == L"楓之谷" && row.commit.empty());
            assert(engine.key({3, 0, 0}, row));
            assert(row.commit == L"楓之谷");
        };
        typeMaple();
        assert(row.preedit == L"風之谷" && !row.candidates.empty() && row.candidates.front() == L"楓之谷");
        assert(std::find(row.candidates.begin(), row.candidates.end(), L"風之谷") == row.candidates.end());
        pickFirst();
        typeMaple();
        assert(row.preedit == L"楓之谷" && row.candidates.size() >= 2);
        if (row.candidates.front() != L"楓之谷") {
            std::cerr << "Prediction discarded learned composition 楓之谷, first is " << shanjie::utf8(row.candidates.front()) << '\n';
        }
        assert(row.candidates[0] == L"楓之谷" && row.candidates[1] == L"風之谷");
        pickFirst();
    }
    std::cout << "PASS: ordinary learned composition is first and keeps its homophone selectable\n";
    assert(sj_clear_learning());
    {
        constexpr auto whole = "204gjo38 eo3"; // ㄉㄢˋ ㄕㄨㄟˇ ㄚ ㄍㄟˇ
        constexpr auto water = "204gjo3";
        constexpr auto standalone = "204gjo3eo3";
        shanjie::Engine engine;
        shanjie::Snapshot row;
        const auto reopen = [&] {
            assert(engine.open(argv[1], 0, 0, true, true, L"dictionary.tsv", true));
            assert(sj_engine_options(engine.native(), (1u << 21) | (1u << 27)));
            assert(engine.smartInput(1, row));
        };
        const auto press = [&](unsigned kind) { assert(engine.key({kind, 0, 0}, row)); };
        const auto type = [&](const char* keys) {
            assert(engine.reset(true, row));
            assert(engine.prediction(true, row));
            engine.context(L"");
            for (unsigned char ch : std::string(keys)) {
                assert(engine.key({ch == ' ' ? 2u : 1u, ch == ' ' ? 0u : ch, 0}, row));
            }
            assert(row.commit.empty());
        };
        const auto openOrdinary = [&] {
            assert(engine.prediction(false, row));
            press(11);
            press(10);
            assert(!row.prediction && row.selected >= 0);
        };
        const auto visible = [&](const wchar_t* word) {
            return std::find(row.candidates.begin(), row.candidates.end(), word);
        };
        const auto findOrdinary = [&](const wchar_t* word) {
            for (;;) {
                const auto it = visible(word);
                if (it != row.candidates.end()) return static_cast<int>(row.first + (it - row.candidates.begin()));
                if (row.first + row.candidates.size() >= row.total) return -1;
                const auto first = row.first;
                press(2);
                assert(row.first > first);
            }
        };
        const auto select = [&](int index) {
            assert(index >= 0);
            const auto position = [&] { return static_cast<int>(row.first) + row.selected; };
            while (position() != index) {
                const auto before = position();
                press(before < index ? 8 : 7);
                assert(position() != before);
            }
            press(3);
        };
        const auto submitSelection = [&](const wchar_t* preferred) {
            const auto sent = row.commit;
            press(12);
            press(3);
            assert(sent + row.commit == preferred && row.preedit.empty());
        };
        const auto expectPreferred = [&](const char* keys, const wchar_t* word, const wchar_t* other) {
            type(keys);
            if (row.preedit != word || row.candidates.empty() || row.candidates.front() != word) {
                std::cerr << "Expected " << shanjie::utf8(word) << ", composition " << shanjie::utf8(row.preedit)
                          << ", prediction " << (row.candidates.empty() ? "(empty)" : shanjie::utf8(row.candidates.front())) << '\n';
            }
            assert(row.preedit == word && row.prediction && !row.candidates.empty() && row.candidates.front() == word);
            if (other) assert(visible(other) != row.candidates.end());
            openOrdinary();
            assert(!row.candidates.empty() && row.candidates.front() == word);
            if (other) assert(findOrdinary(other) >= 0);
            type(keys);
            press(3); // The preferred text is submitted without opening a candidate list.
            assert(row.commit == word && row.preedit.empty());
        };
        reopen();
        int lastRank = 0;
        int lastShortRank = 0;
        for (unsigned count = 0; count < 3; ++count) {
            type(water);
            openOrdinary();
            if (count > 0) assert(row.first == 0 && visible(L"彈") != row.candidates.end());
            const int shortRank = findOrdinary(L"彈");
            assert(shortRank >= 0 && (count == 0 || shortRank < lastShortRank));
            std::cout << "Two-syllable entry after " << count << " corrections: " << shortRank + 1 << std::endl;
            lastShortRank = shortRank;
            type(whole);
            assert(row.preedit == L"淡水阿給" && visible(L"彈水阿給") == row.candidates.end());
            openOrdinary();
            if (count > 0) assert(row.first == 0 && visible(L"彈") != row.candidates.end());
            const int rank = findOrdinary(L"彈");
            assert(rank >= 0);
            std::cout << "Single-character rank after " << count << " corrections: " << rank + 1 << std::endl;
            if (count > 0) assert(rank < lastRank);
            lastRank = rank;
            select(rank);
            submitSelection(L"彈水阿給");
        }
        expectPreferred(whole, L"彈水阿給", nullptr);
        expectPreferred(water, L"彈水", L"淡水");
        type(whole);
        openOrdinary();
        select(findOrdinary(L"淡水"));
        assert(engine.reset(true, row)); // An unsubmitted switch does not replace the preference.
        expectPreferred(whole, L"彈水阿給", nullptr);
        for (bool original : {true, false}) {
            const auto choice = original ? L"淡水" : L"彈水";
            const auto compound = original ? L"淡水阿給" : L"彈水阿給";
            type(whole);
            openOrdinary();
            select(findOrdinary(choice));
            submitSelection(compound);
            reopen();
            expectPreferred(whole, compound, original ? L"彈水阿給" : L"淡水阿給");
            expectPreferred(water, choice, original ? L"彈水" : L"淡水");
        }
        type(water);
        press(13);
        assert(row.selected >= 0 && visible(L"淡水") != row.candidates.end());
        select(static_cast<int>(visible(L"淡水") - row.candidates.begin()));
        submitSelection(L"淡水");
        expectPreferred(water, L"淡水", L"彈水");
        type(water);
        openOrdinary();
        select(findOrdinary(L"彈水"));
        submitSelection(L"彈水");
        expectPreferred(water, L"彈水", L"淡水");

        assert(sj_clear_learning());
        reopen();
        for (unsigned count = 0; count < 3; ++count) {
            type(standalone);
            openOrdinary();
            select(findOrdinary(L"彈"));
            submitSelection(L"彈水給");
        }
        type(standalone);
        assert(visible(L"彈水給") == row.candidates.end());
        openOrdinary();
        assert(row.candidates.front() == L"彈水" && findOrdinary(L"彈水給") == -1);
    }
    std::cout << "PASS: dictionary phrase boundaries, progressive single-character rank, and last confirmed homophone\n";
    std::cout << "PASS: three corrected phrases add both the word and the phrase despite auto-submit\n";
    std::cout << "PASS: latest model, required class pairing, passive/entered prediction, live off, key options and composed punctuation\n";
    std::cout << "PASS: candidate policy, Unicode/symbols, interleaved learning, personal dictionary, associations, pinyin\n";
}
