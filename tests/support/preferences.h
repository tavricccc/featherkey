#pragma once
#include <string>
struct Preferences {
    bool windowsKeys = true;
    bool verticalCandidates = true;
    bool shiftToggle = true;
    bool ctrlSpaceToggle = false;
    bool widthToggle = true;
    bool ctrlPunctuation = true;
    unsigned ranking = 0;
    bool prediction = false;
    bool demote = true;
    bool useContext = true;
    bool initialChinese = true;
    bool initialFullWidth = false;
    unsigned shiftSide = 0; // 0: both, 1: left, 2: right.
    bool capsLockEnglish = false;
    bool pinyinSpaceConverts = false;
    bool backquoteSymbols = false;
    bool codeInput = true;
    bool learning = true;
    bool associations = false;
    unsigned keyboard = 0; // Profile / Standard / Eten / Hanyu / Taiwan.
    bool alphanumeric = true;
    bool symbolKeyboard = true;
    bool standaloneTones = false;
    bool ctrlBackslash = false;
    bool forgetCandidate = false;
    bool modeIndicator = true;
    std::wstring dictionary = L"dictionary.tsv";
    unsigned theme = 0; // System / Light / Dark.
    unsigned fontSize = 16;
};
Preferences loadPreferences();
