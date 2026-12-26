#pragma once
#include <windows.h>
#include <string>

// The layered popup draws its own text and buttons. Query only our isolated
// fixture and use its DPI-adjusted client positions for real mouse messages.
namespace word_popup {
enum Field : WPARAM { Reading = 1, Detail, AddLabel, ModelId, Builtin, Model, CancelButton, AddButton };
enum Membership { Pending = 0, Absent, Present, Exact };

inline LRESULT query(HWND popup, Field field, LPARAM index = 0) {
    return SendMessageW(popup, WM_APP + 206, field, index);
}

inline std::wstring text(HWND popup, Field field) {
    std::wstring result;
    for (int i = 0; i < 1024; ++i) {
        auto unit = query(popup, field, i);
        if (!unit) break;
        result.push_back(static_cast<wchar_t>(unit));
    }
    return result;
}
}
