// Private real-TSF fixture: no registration, foreground activation or desktop input.
#define wmain previous_smoke_main
#include "tsf_smoke.cpp"
#undef wmain
void pump() { MSG m; while(PeekMessageW(&m,nullptr,0,0,PM_REMOVE)){TranslateMessage(&m);DispatchMessageW(&m);} }
HWND panel() { HWND window=nullptr; while((window=FindWindowExW(nullptr,window,L"Shanjie.AddWord.Popup.v1",nullptr))) {
    DWORD pid=0;GetWindowThreadProcessId(window,&pid);if(pid==GetCurrentProcessId())return window;
} return nullptr; }
int wmain(int argc,wchar_t**argv) {
    require(argc==3,900);std::wstring scenario=argv[2];
    const bool rootLookup = scenario.starts_with(L"root-lookup-");
    require(rootLookup || GetEnvironmentVariableW(L"SHANJIE_HEADLESS",nullptr,0)>0,901);
    // Isolate from the user's resident helper. A ready helper correctly disables
    // the legacy TSF gesture on its own desktop; that is not a popup regression.
    auto desktopName=L"Shanjie.Compat."+std::to_wstring(GetCurrentProcessId());
    auto desktop=CreateDesktopW(desktopName.c_str(),nullptr,nullptr,0,GENERIC_ALL,nullptr);
    require(desktop!=nullptr&&SetThreadDesktop(desktop),980);
    std::puts("PRIVATE DESKTOP ready (never switched)");std::fflush(stdout);
    require(SUCCEEDED(CoInitializeEx(nullptr,COINIT_APARTMENTTHREADED)),902);
    auto dll=LoadLibraryW(argv[1]);require(dll!=nullptr,903);
    auto get=(HRESULT(WINAPI*)(REFCLSID,REFIID,void**))GetProcAddress(dll,"DllGetClassObject");require(get!=nullptr,904);
    ComPtr<IClassFactory> factory;require(SUCCEEDED(get(ServiceId,IID_PPV_ARGS(&factory))),905);
    ComPtr<ITfTextInputProcessorEx> tip;require(SUCCEEDED(factory->CreateInstance(nullptr,IID_PPV_ARGS(&tip))),906);
    ComPtr<ITfThreadMgr> thread;require(SUCCEEDED(CoCreateInstance(CLSID_TF_ThreadMgr,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&thread))),907);
    ComPtr<ITfThreadMgrEx> extended;thread.As(&extended);TfClientId client=0;
    require(SUCCEEDED(extended->ActivateEx(&client,TF_TMAE_NOACTIVATETIP|TF_TMAE_NOACTIVATEKEYBOARDLAYOUT)),908);
    ComPtr<ITfDocumentMgr> doc;require(SUCCEEDED(thread->CreateDocumentMgr(&doc)),909);
    ComPtr<Store> store;store.Attach(new Store);store->layoutReady=true;
    if (rootLookup) store->scopeAttribute = ScopeAttribute::Empty;
    if(scenario.starts_with(L"privacy-")) {
        store->text=L"隔離測試前文";store->selection.acpStart=store->selection.acpEnd=LONG(store->text.size());store->privacyBoundary=LONG(store->text.size());
        if(scenario==L"privacy-private")store->inputScope=IS_PRIVATE;
        if(scenario==L"privacy-password")store->inputScope=IS_PASSWORD;
        if(scenario==L"privacy-pin")store->inputScope=IS_NUMERIC_PIN;
        if (scenario.starts_with(L"privacy-pin-set-")) store->inputScope = IS_ALPHANUMERIC_PIN_SET;
        if (scenario == L"privacy-no-scope") store->scopeAttribute = ScopeAttribute::Empty;
        if (scenario == L"privacy-property-unavailable" || scenario == L"privacy-richedit-unlabelled") store->scopeAttribute = ScopeAttribute::Missing;
        if (scenario.starts_with(L"privacy-query-failed-")) store->scopeProbe = std::make_shared<ScopeProbe>();
    }
    store->readOnly=scenario==L"word-readonly"||scenario.starts_with(L"status-readonly");
    if(scenario.ends_with(L"-disjoint")) {
        store->staticFlags=TS_SS_DISJOINTSEL|TS_SS_REGIONS|TS_SS_TKBAUTOCORRECTENABLE|TS_SS_TKBPREDICTIONENABLE;
    } else if(scenario==L"status-writable-regions") {
        store->staticFlags=TS_SS_REGIONS|TS_SS_TKBAUTOCORRECTENABLE;
    }
    WNDCLASSW wc{};wc.lpfnWndProc=DefWindowProcW;wc.hInstance=GetModuleHandleW(nullptr);wc.lpszClassName=L"Shanjie.Compat0122.Test";RegisterClassW(&wc);
    store->window=CreateWindowW(wc.lpszClassName,L"Private fixture",WS_OVERLAPPEDWINDOW,-12000,-12000,800,400,nullptr,nullptr,wc.hInstance,nullptr);
    require(store->window!=nullptr,910);ShowWindow(store->window,SW_SHOWNOACTIVATE);
    if (rootLookup) SetFocus(store->window);
    HWND passwordOwner=nullptr;
    if(scenario==L"privacy-native-password"){
        passwordOwner=store->window;
        store->window=CreateWindowW(L"EDIT",L"",WS_CHILD|WS_VISIBLE|ES_PASSWORD,0,0,100,24,passwordOwner,nullptr,wc.hInstance,nullptr);
        require(store->window!=nullptr,1130);SetFocus(store->window);require(GetFocus()==store->window,1131);
    }
    if(scenario==L"privacy-richedit-unlabelled"){
        // Windows 11 Notepad hosts its text in a RichEdit window that reports no input scope.
        require(LoadLibraryW(L"msftedit.dll")!=nullptr,1132);
        passwordOwner=store->window;
        store->window=CreateWindowW(L"RICHEDIT50W",L"",WS_CHILD|WS_VISIBLE|ES_MULTILINE,0,0,100,24,passwordOwner,nullptr,wc.hInstance,nullptr);
        require(store->window!=nullptr,1133);SetFocus(store->window);require(GetFocus()==store->window,1134);
    }
    ComPtr<ITfContext> context;TfEditCookie cookie;
    require(SUCCEEDED(doc->CreateContext(client,0,store.Get(),&context,&cookie))&&SUCCEEDED(doc->Push(context.Get()))&&SUCCEEDED(thread->SetFocus(doc.Get())),911);
    ComPtr<ITfClientId> ids;thread.As(&ids);TfClientId serviceClient;require(SUCCEEDED(ids->GetClientId(ServiceId,&serviceClient)),912);
    ComPtr<ThreadProxy> proxy;proxy.Attach(new ThreadProxy(thread.Get(),true));
    require(SUCCEEDED(tip->ActivateEx(proxy.Get(),serviceClient,rootLookup ? 0 : TF_TMAE_UIELEMENTENABLEDONLY)),913);
    ComPtr<ITfKeyEventSink> keys;tip.As(&keys);ComPtr<ITfThreadMgrEventSink> focus;tip.As(&focus);
    ComPtr<ITfCompartmentMgr> mgr;proxy.As(&mgr);ComPtr<ITfCompartment> mode;mgr->GetCompartment(GUID_COMPARTMENT_KEYBOARD_OPENCLOSE,&mode);
    VARIANT v{};v.vt=VT_I4;v.lVal=1;require(SUCCEEDED(mode->SetValue(serviceClient,&v)),914);
    auto chinese=[&]{VARIANT v{};require(SUCCEEDED(mode->GetValue(&v)),915);bool on=v.vt==VT_I4&&v.lVal;VariantClear(&v);return on;};
    auto keyboard=[&](int key,int extra=0){BYTE state[256]{};if(key)state[key]=0x80;if(key==VK_RSHIFT||key==VK_LSHIFT)state[VK_SHIFT]=0x80;if(key==VK_LCONTROL)state[VK_CONTROL]=0x80;if(extra)state[extra]=0x80;require(SetKeyboardState(state),916);};
    auto flags=[](int key,bool up){return LPARAM(1)|(LPARAM(MapVirtualKeyW(key,MAPVK_VK_TO_VSC))<<16)|(up?(LPARAM(3)<<30):0);};
    auto down=[&](int key){BOOL test=FALSE,eaten=FALSE;auto f=flags(key,false);require(SUCCEEDED(keys->OnTestKeyDown(context.Get(),key,f,&test)),917);if(test)require(SUCCEEDED(keys->OnKeyDown(context.Get(),key,f,&eaten)),918);};
    auto up=[&](int key){BOOL e=FALSE;auto f=flags(key,true);require(SUCCEEDED(keys->OnTestKeyUp(context.Get(),key,f,&e)),919);require(SUCCEEDED(keys->OnKeyUp(context.Get(),key,f,&e)),920);};
    auto compositions=[&]{ComPtr<ITfContextComposition> c;context.As(&c);ComPtr<IEnumITfCompositionView> e;c->EnumCompositions(&e);ComPtr<ITfCompositionView> first;ULONG count=0;e->Next(1,&first,&count);return count;};
    if (rootLookup) {
        const bool prediction = scenario == L"root-lookup-prediction";
        auto press = [&](int key) {
            keyboard(0);
            down(key);
            up(key);
            pump();
        };
        auto visibleWindow = [](const wchar_t* name) {
            HWND window = nullptr;
            while ((window = FindWindowExW(nullptr, window, name, nullptr))) {
                DWORD process = 0;
                GetWindowThreadProcessId(window, &process);
                if (process == GetCurrentProcessId() && IsWindowVisible(window)) return true;
            }
            return false;
        };
        ComPtr<ITfUIElementMgr> manager;
        require(SUCCEEDED(thread.As(&manager)), 1360);
        auto words = [&] {
            ComPtr<IEnumTfUIElements> elements;
            require(SUCCEEDED(manager->EnumUIElements(&elements)), 1361);
            ComPtr<ITfUIElement> item;
            ULONG found = 0;
            std::vector<std::wstring> result;
            if (elements->Next(1, &item, &found) != S_OK) return result;
            ComPtr<ITfCandidateListUIElement> list;
            UINT count = 0;
            require(found == 1 && SUCCEEDED(item.As(&list)) && SUCCEEDED(list->GetCount(&count)), 1362);
            for (UINT i = 0; i < count; ++i) {
                BSTR word = nullptr;
                require(SUCCEEDED(list->GetString(i, &word)) && word, 1363);
                result.emplace_back(word, SysStringLen(word));
                SysFreeString(word);
            }
            return result;
        };
        const int dayAndMoon[] = {'B', '4', 'M', VK_OEM_COMMA, '4'};
        for (int key : dayAndMoon) press(key);
        require(store->text == L"日月" && store->selection.acpStart == 2 && compositions() == 1, 1364);
        require(visibleWindow(L"ShanjieRustCandidates") && !visibleWindow(L"Shanjie.Selection.Notice.v2"), 1365);
        const auto initial = words();
        if (prediction) require(initial.size() > 1 && initial.front().starts_with(L"日月"), 1366);
        else require(initial.empty(), 1367);
        press(VK_LEFT);
        press(VK_LEFT);
        require(store->selection.acpStart == 0 && words() == initial, 1409);
        press(VK_RIGHT);
        require(store->text == L"日月" && store->selection.acpStart == 1 && words() == initial, 1368);
        press(VK_RIGHT);
        require(store->text == L"日月" && store->selection.acpStart == 2 && words() == initial, 1369);

        const int openCandidates = prediction ? VK_TAB : VK_DOWN;
        press(openCandidates);
        const auto beforeFold = words();
        require(beforeFold.size() > 1, 1401);
        press(VK_UP);
        require(words().empty() && store->text == L"日月" && compositions() == 1, 1402);
        press(VK_UP);
        press(VK_RIGHT);
        press(VK_ESCAPE);
        require(words().empty() && store->text == L"日月" && store->selection.acpStart == 2, 1403);

        if (prediction) {
            // The prediction still replaces the original two readings when picked from a middle caret.
            press(VK_LEFT);
            press(VK_TAB);
            require(store->selection.acpStart == 1 && words() == initial, 1370);
            press(VK_RIGHT);
            press(VK_RETURN);
            require(store->text == initial[1], 1371);
        } else {
            press(VK_DOWN);
            const auto listed = words();
            require(listed.size() > 1 && listed.front() == L"月", 1372);
            press(VK_LEFT);
            press(VK_RIGHT);
            const auto afterNavigation = words();
            require(afterNavigation.size() > 1 && afterNavigation[1] == listed[1], 1373);
            press('2');
            require(store->text == L"日" + afterNavigation[1], 1374);
        }
        const auto chosen = store->text;
        if (compositions()) press(VK_RETURN);
        require(store->text == chosen && compositions() == 0, 1375);
        require(visibleWindow(L"ShanjieRustCandidates") && words().empty(), 1376);

        for (int key : dayAndMoon) press(key);
        require(store->text == chosen + L"日月" && compositions() == 1, 1404);
        press(openCandidates);
        require(words().size() > 1, 1405);
        press(VK_UP);
        require(words().empty() && store->text == chosen + L"日月", 1406);
        press(VK_UP);
        press(VK_RIGHT);
        if (prediction) press(VK_LEFT);
        press(VK_RETURN);
        const auto root = chosen + (prediction ? L"明" : L"冐");
        require(store->text == root && compositions() == 1, 1407);
        press(VK_RETURN);
        require(store->text == root && compositions() == 0, 1408);

        if (!prediction) {
            for (int key : dayAndMoon) press(key);
            press(VK_DOWN);
            const auto ordinary = words();
            require(!ordinary.empty() && ordinary.front() == L"月", 1410);
            press(VK_RIGHT);
            press(VK_RETURN);
            require(store->text == root + L"日月" && compositions() == 1, 1411);
            press(VK_ESCAPE);
            require(store->text == root && compositions() == 0, 1412);
        }

        for (int key : dayAndMoon) press(key);
        if (prediction) require(words().size() > 1, 1413);
        press(VK_RIGHT);
        press(VK_RIGHT);
        press(VK_RETURN);
        const auto secondRoot = root + L"冐";
        require(store->text == secondRoot && compositions() == 1, 1414);
        press(VK_RETURN);
        require(store->text == secondRoot && compositions() == 0, 1415);

        for (int key : dayAndMoon) press(key);
        press(VK_RIGHT);
        press(VK_LEFT);
        press(VK_RETURN);
        require(store->text == secondRoot + L"日月" && compositions() == 0, 1416);
    } else if(scenario.starts_with(L"shift-retain-")) {
        auto tapShift=[&]{
            keyboard(VK_RSHIFT);down(VK_RSHIFT);
            keyboard(0);up(VK_RSHIFT);pump();
        };
        keyboard(0);
        for(int key:{'S','U','3','2','8'})down(key);
        require(store->text.starts_with(L"你")&&store->text!=L"你"&&compositions()==1,1164);
        tapShift();
        require(!chinese()&&store->text==L"你"&&compositions()==1,1165);
        keyboard(VK_SHIFT);down('G');keyboard(0);
        for(int key:{'I','T','H','U','B','2'})down(key);
        keyboard(VK_SHIFT);down('1');keyboard(0);
        require(store->text==L"你Github2!"&&compositions()==1,1166);
        keyboard(VK_LCONTROL);
        BOOL offered=TRUE;
        require(SUCCEEDED(keys->OnTestKeyDown(context.Get(),'A',flags('A',false),&offered))&&!offered,1167);
        keyboard(0);tapShift();
        require(chinese()&&store->text==L"你Github2!"&&compositions()==1,1168);
        for(int key:{'C','L','3'})down(key);
        require(store->text==L"你Github2!好"&&compositions()==1,1169);
        down(VK_RETURN);
        auto expected=scenario==L"shift-retain-shanjie"?L"你 Github2!好":L"你Github2!好";
        require(store->text==expected&&compositions()==0,1170);

        store->externalText(L"");
        down('2');down('8');require(compositions()==1,1171);
        tapShift();
        require(!chinese()&&store->text.empty()&&compositions()==0,1172);
        tapShift();
        for(int key:{'S','U','3'})down(key);
        tapShift();down('B');down(VK_RETURN);
        expected=scenario==L"shift-retain-shanjie"?L"你 b":L"你b";
        require(!chinese()&&store->text==expected&&compositions()==0,1173);
        BOOL eaten=FALSE;
        require(SUCCEEDED(keys->OnKeyDown(context.Get(),'A',flags('A',false),&eaten))
            &&!eaten&&store->text==expected&&compositions()==0,1174);
    } else if (scenario==L"punctuation-mcbopomofo") {
        keyboard(VK_SHIFT);
        for (int key='2';key<='8';++key) down(key);
        down(VK_OEM_7);
        down('1');
        keyboard(0);
        down(VK_OEM_7);
        down(VK_OEM_5);
        constexpr auto expected=L"＠＃＄％︿＆＊；！、＼";
        require(store->text==expected&&compositions()==1,1180);
        down(VK_RETURN);
        require(store->text==expected&&compositions()==0,1181);
    } else if (scenario.starts_with(L"half-punctuation-")) {
        keyboard(0);
        for (int key:{'S','U','3'}) down(key);
        keyboard(VK_SHIFT);
        down('1');
        down('9');
        keyboard(0);
        down(VK_OEM_PLUS);
        const auto expected=L"你!（=";
        require(store->text==expected&&compositions()==1,1184);
        down(VK_RETURN);
        require(store->text==expected&&compositions()==0,1185);
    } else if (scenario.starts_with(L"symbol-width-")) {
        if (scenario == L"symbol-width-idle") {
            keyboard(VK_SHIFT);
            down('1');
            require(store->text == L"！" && compositions() == 0, 1396);
            BOOL offered = TRUE;
            require(SUCCEEDED(keys->OnTestKeyDown(context.Get(), '9', flags('9', false), &offered)) && !offered, 1397);
            keyboard(0);
            down(VK_OEM_4);
            require(store->text == L"！［" && compositions() == 0, 1398);
        } else {
            keyboard(0);
            for (int key : {'S', 'U', '3'}) down(key);
            keyboard(VK_SHIFT);
            down('1');
            down('9');
            keyboard(0);
            down(VK_OEM_4);
            const auto expected = scenario == L"symbol-width-default" ? L"你!([" : L"你！(［";
            require(store->text == expected && compositions() == 1, 1399);
            down(VK_RETURN);
            require(store->text == expected && compositions() == 0, 1400);
        }
    } else if (scenario.starts_with(L"spacing-english")) {
        v.lVal = 0;
        require(SUCCEEDED(mode->SetValue(serviceClient, &v)) && !chinese(), 1140);
        store->externalText(L"漢");
        store->privacyBoundary = 1;
        keyboard(0);
        BOOL offered = FALSE, eaten = FALSE;
        require(SUCCEEDED(keys->OnTestKeyDown(context.Get(), 'A', flags('A', false), &offered)), 1141);
        require(bool(offered) == (scenario == L"spacing-english"), 1142);
        require(SUCCEEDED(keys->OnKeyDown(context.Get(), 'A', flags('A', false), &eaten)), 1143);
        if (scenario == L"spacing-english") {
            require(eaten && store->text == L"漢 a" && store->prefixReadsBeforeWrite > 0, 1144);
            require(compositions() == 0 && store->selection.acpStart == 3, 1145);
            auto reads = store->prefixReads;
            require(SUCCEEDED(keys->OnTestKeyDown(context.Get(), 'B', flags('B', false), &offered)) && !offered, 1146);
            require(SUCCEEDED(keys->OnKeyDown(context.Get(), 'B', flags('B', false), &eaten)) && !eaten, 1147);
            require(store->prefixReads == reads && store->text == L"漢 a", 1148);

            // Simulate host insertion followed by movement back behind the Han character.
            store->externalText(L"漢 ab");
            require(SUCCEEDED(keys->OnTestKeyDown(context.Get(), VK_LEFT, flags(VK_LEFT, false), &offered)) && !offered, 1149);
            store->externalCaret(1);
            keyboard(VK_SHIFT);
            require(SUCCEEDED(keys->OnKeyDown(context.Get(), 'C', flags('C', false), &eaten)) && eaten, 1150);
            require(store->text == L"漢 C ab" && compositions() == 0, 1151);

            // Caps Lock toggled on in English mode still inserts the CJK space after a Han character.
            store->externalCaret(1);
            BYTE caps[256]{};
            caps[VK_CAPITAL] = 0x01;
            require(SetKeyboardState(caps), 1157);
            require(SUCCEEDED(keys->OnTestKeyDown(context.Get(), 'F', flags('F', false), &offered)) && offered, 1158);
            require(SUCCEEDED(keys->OnKeyDown(context.Get(), 'F', flags('F', false), &eaten)) && eaten, 1159);
            require(store->text == L"漢 F C ab" && compositions() == 0, 1182);

            // Direct host compartment switch to Chinese and back clears English continuation after Chinese commit.
            keyboard(0);
            v.lVal = 1;
            require(SUCCEEDED(mode->SetValue(serviceClient, &v)) && chinese(), 1183);
            for (int key : {int('S'), int('U'), int('3'), VK_RETURN}) down(key);
            require(store->text == L"漢 F 你 C ab" && compositions() == 0, 1184);
            v.lVal = 0;
            require(SUCCEEDED(mode->SetValue(serviceClient, &v)) && !chinese(), 1185);
            require(SUCCEEDED(keys->OnTestKeyDown(context.Get(), 'G', flags('G', false), &offered)) && offered, 1186);
            require(SUCCEEDED(keys->OnKeyDown(context.Get(), 'G', flags('G', false), &eaten)) && eaten, 1187);
            require(store->text == L"漢 F 你 g C ab" && compositions() == 0, 1188);

            // After a non-Han character the key is not claimed at all: IMM32 hosts drop a claimed key handed back.
            require(SUCCEEDED(keys->OnTestKeyDown(context.Get(), VK_LEFT, flags(VK_LEFT, false), &offered)) && !offered, 1294);
            store->externalCaret(7);
            require(SUCCEEDED(keys->OnTestKeyDown(context.Get(), 'H', flags('H', false), &offered)) && !offered, 1295);
            require(store->text == L"漢 F 你 g C ab" && compositions() == 0, 1296);

            // Keypad digits outside a composition follow the document, not the last character this IME sent (#365).
            v.lVal = 1;
            require(SUCCEEDED(mode->SetValue(serviceClient, &v)) && chinese(), 1525);
            store->externalText(L"漢");
            down(VK_NUMPAD3);
            down(VK_NUMPAD0);
            if (compositions()) down(VK_RETURN);
            require(store->text == L"漢 30" && compositions() == 0, 1526);
            for (int key : {int('S'), int('U'), int('3'), VK_RETURN}) down(key);
            require(store->text == L"漢 30 你" && compositions() == 0, 1527);
            store->externalText(L"漢 30 你 ");
            down(VK_NUMPAD3);
            if (compositions()) down(VK_RETURN);
            require(store->text == L"漢 30 你 3" && compositions() == 0, 1528);
            store->externalText(L"漢");
            down(VK_NUMPAD3);
            if (compositions()) down(VK_RETURN);
            require(store->text == L"漢 3" && compositions() == 0, 1530);
            v.lVal = 0;
            require(SUCCEEDED(mode->SetValue(serviceClient, &v)) && !chinese(), 1529);
            store->externalText(L"漢 F 你 g C ab");

            // Modified keys still reach the host, including Ctrl+Alt and the next key in a private field.
            keyboard(VK_CONTROL, VK_MENU);
            require(SUCCEEDED(keys->OnTestKeyDown(context.Get(), 'D', flags('D', false), &offered)) && !offered, 1152);
            require(SUCCEEDED(keys->OnKeyDown(context.Get(), 'D', flags('D', false), &eaten)) && !eaten, 1153);
            store->scopeChanged(IS_PASSWORD);
            store->externalCaret(1);
            pump();
            reads = store->prefixReads;
            keyboard(0);
            require(SUCCEEDED(keys->OnKeyDown(context.Get(), 'E', flags('E', false), &eaten)) && !eaten, 1154);
            require(store->text == L"漢 F 你 g C ab" && store->prefixReads == reads, 1155);
        } else {
            require(!eaten && store->text == L"漢" && store->prefixReads == 0, 1156);
        }
    } else if(scenario==L"privacy-disabled") {
        ComPtr<ITfCompartmentMgr> cm;ComPtr<ITfCompartment> disabled;require(SUCCEEDED(context.As(&cm))&&SUCCEEDED(cm->GetCompartment(GUID_COMPARTMENT_KEYBOARD_DISABLED,&disabled)),1132);
        require(SUCCEEDED(disabled->SetValue(client,&v)),1133);
        keyboard(0);for(int key:{int('S'),VK_RETURN,VK_TAB,VK_DOWN}){
            BOOL accepted=TRUE;require(SUCCEEDED(keys->OnTestKeyDown(context.Get(),key,flags(key,false),&accepted))&&!accepted,1134);
        }
        require(store->prefixReads==0&&store->text==L"隔離測試前文",1135);
        std::puts("privacy prefix_reads=0 (keyboard-disabled compartment)");
    } else if(scenario.starts_with(L"modifiers-")) {
        keyboard(0);
        if(scenario==L"modifiers-english") {
            keyboard(VK_SHIFT);for(int key:{'H','T','T','P'})down(key);keyboard(0);
            require(store->text==L"HTTP" && compositions()==1,1100);
        } else if(scenario!=L"modifiers-empty") {
            for(int key:{'S','U','3'})down(key);
            if(scenario==L"modifiers-candidates")down(VK_DOWN);
            require(!store->text.empty() && compositions()==1,1101);
        }
        auto before=store->text;auto caret=store->selection;
        for(int modifiers:{1,2,3,4,5,6,7,8,9,10,11})for(int key:{int('A'),VK_RETURN,VK_TAB,VK_UP,VK_DOWN,VK_LEFT,VK_NEXT}) {
            BYTE state[256]{};
            if(modifiers&1)state[VK_MENU]=state[VK_RMENU]=0x80;
            if(modifiers&2)state[VK_CONTROL]=state[VK_LCONTROL]=0x80;
            if(modifiers&4)state[VK_LWIN]=0x80;
            if(modifiers&8)state[VK_RWIN]=0x80;
            require(SetKeyboardState(state),1102);
            BOOL test=TRUE,eaten=TRUE;auto f=flags(key,false);
            require(SUCCEEDED(keys->OnTestKeyDown(context.Get(),key,f,&test))&&!test,1103);
            require(SUCCEEDED(keys->OnKeyDown(context.Get(),key,f,&eaten))&&!eaten,1104);
            require(store->text==before && store->selection.acpStart==caret.acpStart && store->selection.acpEnd==caret.acpEnd,1105);
        }
        keyboard(VK_CONTROL,VK_MENU);BOOL accepted=FALSE;
        if(scenario==L"modifiers-empty") {
            // Alt shortcuts can be delivered through the TSF preserved-key route.
            TF_PRESERVEDKEY chord{VK_OEM_COMMA,TF_MOD_CONTROL|TF_MOD_ALT};
            GUID id{};
            require(proxy->GetPreservedKey(context.Get(),&chord,&id)==S_OK,1501);
            require(SUCCEEDED(keys->OnPreservedKey(context.Get(),id,&accepted)) && accepted,1502);
            require(store->text.empty() && compositions()==0,1503);
            // The panel searches by Zhuyin, without touching the document, and Enter types the best result (句號).
            keyboard(0);for(int key : {'R','M','4','C','L','4'}) down(key);
            require(store->text.empty() && compositions()==0,1509);
            down(VK_RETURN);
            require(store->text==L"。" && compositions()==0,1504);
            down(VK_ESCAPE);
            wchar_t local[32768];GetEnvironmentVariableW(L"LOCALAPPDATA",local,32768);
            auto path=std::wstring(local)+L"\\Featherkey\\profile.ini";
            require(WritePrivateProfileStringW(L"shortcuts",L"symbol_keyboard",L"0",path.c_str()),1505);
            localNotify(L"Shanjie.ProfileChanged.v2");
            require(proxy->GetPreservedKey(context.Get(),&chord,&id)==S_FALSE,1506);
            require(WritePrivateProfileStringW(L"shortcuts",L"symbol_keyboard",L"1",path.c_str()),1507);
            localNotify(L"Shanjie.ProfileChanged.v2");
            require(proxy->GetPreservedKey(context.Get(),&chord,&id)==S_OK,1508);
            keyboard(VK_CONTROL,VK_MENU);
            require(SUCCEEDED(keys->OnPreservedKey(context.Get(),id,&accepted)) && accepted,1510);
            // Escape clears a search; Enter keeps the panel open and the next key starts another search. English works too.
            keyboard(0);down('R');down(VK_ESCAPE);for(int key : {'E','U','R','O'}) down(key);down(VK_RETURN);
            for(int key : {'E','U','R','O'}) down(key);down(VK_RETURN);down(VK_ESCAPE);
            require(store->text==L"。€€" && compositions()==0,1511);
            keyboard(VK_CONTROL,VK_MENU);accepted=FALSE;
        }
        require(SUCCEEDED(keys->OnTestKeyDown(context.Get(),VK_OEM_COMMA,flags(VK_OEM_COMMA,false),&accepted))&&accepted,1106);
        BOOL eaten=FALSE;require(SUCCEEDED(keys->OnKeyDown(context.Get(),VK_OEM_COMMA,flags(VK_OEM_COMMA,false),&eaten))&&eaten,1107);
        keyboard(0);down(VK_ESCAPE);
        // Ctrl+Alt+comma also opens the panel in English mode, and it keeps the keys from the document.
        auto english=store->text;v.lVal=0;require(SUCCEEDED(mode->SetValue(serviceClient,&v))&&!chinese(),1290);
        keyboard(VK_CONTROL,VK_MENU);accepted=FALSE;eaten=FALSE;
        require(SUCCEEDED(keys->OnTestKeyDown(context.Get(),VK_OEM_COMMA,flags(VK_OEM_COMMA,false),&accepted))&&accepted,1291);
        require(SUCCEEDED(keys->OnKeyDown(context.Get(),VK_OEM_COMMA,flags(VK_OEM_COMMA,false),&eaten))&&eaten,1292);
        keyboard(0);
        for(int key : {'R','M','4','C','L','4'}) down(key);
        require(store->text==english,1512);
        down(VK_RETURN);require(store->text==english+L"。"&&compositions()==0,1293);
        std::puts("EVIDENCE synthetic SetKeyboardState + TSF callbacks; no hardware or foreground App acceptance");
    } else if(scenario.starts_with(L"privacy-")) {
        ComPtr<ITfUIElementMgr> ui;ComPtr<IEnumTfUIElements> elements;
        require(SUCCEEDED(thread.As(&ui)),1114);
        auto composeAndPick = [&] {
            keyboard(0);
            // Three syllables: upstream learns a single character only after two Han characters, never alone at sentence start.
            for (int i = 0; i < 3; ++i) for (int key : {'S', 'U', '3'}) down(key);
            require(compositions() == 1, 1190);
            const auto original = store->text.substr(store->privacyBoundary);
            const auto last = original.substr(original.size() - 1);
            down(VK_DOWN);
            elements.Reset();
            require(SUCCEEDED(ui->EnumUIElements(&elements)), 1114);
            ComPtr<ITfUIElement> element; ULONG count = 0;
            require(elements->Next(1, &element, &count) == S_OK && count == 1, 1115);
            ComPtr<ITfCandidateListUIElementBehavior> list; UINT length = 0;
            require(SUCCEEDED(element.As(&list)) && SUCCEEDED(list->GetCount(&length)), 1116);
            UINT choice = length;
            for (UINT i = 0; i < length; ++i) {
                BSTR word = nullptr;
                require(SUCCEEDED(list->GetString(i, &word)), 1117);
                if (word && SysStringLen(word) == 1 && std::wstring(word) != last) choice = i;
                SysFreeString(word);
                if (choice < length) break;
            }
            require(choice < length, 1118);
            require(SUCCEEDED(list->SetSelection(choice)) && SUCCEEDED(list->Finalize()), 1119);
            pump();
            require(store->text.substr(store->privacyBoundary) != original, 1191);
            return store->text;
        };
        wchar_t profile[MAX_PATH]{};require(GetEnvironmentVariableW(L"LOCALAPPDATA",profile,MAX_PATH)>0,1112);
        auto file=std::wstring(profile)+L"\\Featherkey\\learning.tsv";
        auto learningWritten = [&] { return GetFileAttributesW(file.c_str()) != INVALID_FILE_ATTRIBUTES; };
        const auto picked = composeAndPick();
        if(scenario==L"privacy-transition"){
            store->scopeChanged(IS_PRIVATE);store->externalCaret(store->selection.acpEnd);pump();
            require(SUCCEEDED(focus->OnSetFocus(nullptr,doc.Get()))&&SUCCEEDED(thread->SetFocus(nullptr)),1136);Sleep(180);pump();
        } else if (store->scopeProbe) {
            require(store->prefixReadsBeforeWrite > 0 && !learningWritten(), 1192);
            store->scopeProbe->unavailable = true;
            down(VK_RETURN);
            require(store->scopeProbe->failedQueries > 0, 1193);
            require(compositions() == 0 && store->text == picked, 1194);
            require(!learningWritten(), 1195);

            // Start a new composition while the provider is unavailable, then
            // repeat after it recovers to confirm context and learning resume.
            for (bool unavailable : {true, false}) {
                store->scopeProbe->unavailable = unavailable;
                store->privacyBoundary = LONG(store->text.size());
                store->textWrites = 0;
                store->prefixReadsBeforeWrite = 0;
                const auto selected = composeAndPick();
                down(VK_RETURN);
                require(compositions() == 0 && store->text == selected, 1196);
                if (unavailable) require(store->prefixReadsBeforeWrite == 0, 1197);
                require(learningWritten() == !unavailable, 1198);
            }
            std::printf("privacy failed_scope_queries=%u (mid-composition, next start, and recovery checked)\n",
                store->scopeProbe->failedQueries);
        } else {
            down(VK_RETURN);
            require(store->text == picked, 1199);
        }
        require(store->text.starts_with(L"隔離測試前文") && compositions()==0,1110);
        bool paused=store->inputScope!=IS_DEFAULT||scenario==L"privacy-native-password"||
            scenario==L"privacy-property-unavailable";
        if(scenario!=L"privacy-control")require(learningWritten()!=paused,1113);
        // The context lookup precedes the first composition write. TSF itself
        // reads the text store while applying edits, and those reads can vary.
        std::printf("privacy prefix_reads=%u prewrite_prefix_reads=%u (dummy text, isolated profile)\n",
            store->prefixReads, store->prefixReadsBeforeWrite);
        if (scenario == L"privacy-normal" || scenario == L"privacy-no-scope" || scenario == L"privacy-richedit-unlabelled") require(store->prefixReadsBeforeWrite > 0, 1123);
        else if (!store->scopeProbe && scenario != L"privacy-transition") require(store->prefixReadsBeforeWrite == 0, 1124);
    } else if(scenario==L"range-refresh") {
        keyboard(0);for(int key:{'S','U','3'})down(key);auto text=store->text;
        auto before=store->unchangedWrites;down(VK_DOWN);down(VK_ESCAPE);
        require(store->text==text && compositions()==1,1120);
        require(store->unchangedWrites==before,1121); // skip rewriting unchanged preedit when candidate list opens or closes
        down(VK_RETURN);require(store->text==text && compositions()==0,1122);
        std::printf("range writes=%u unchanged=%u; one composition, one final text\n",store->textWrites,store->unchangedWrites);
    } else if(scenario.starts_with(L"status-")) {
        TF_STATUS status{};require(SUCCEEDED(context->GetStatus(&status)),1000);
        require(status.dwStaticFlags==store->staticFlags,1001);
        require(((status.dwDynamicFlags&TF_SD_READONLY)!=0)==store->readOnly,1002);
        keyboard(0);BOOL accepted=FALSE;
        require(SUCCEEDED(keys->OnTestKeyDown(context.Get(),'S',flags('S',false),&accepted)),1003);
        require(bool(accepted)!=store->readOnly,1004);
        if(store->readOnly) {
            keyboard(VK_RSHIFT);accepted=TRUE;
            require(SUCCEEDED(keys->OnTestKeyDown(context.Get(),VK_RSHIFT,flags(VK_RSHIFT,false),&accepted))&&!accepted,1005);
            keyboard(0);require(store->text.empty()&&chinese(),1006);
        } else {
            for(int key:{'S','U','3','\r'})down(key);
            require(store->text==L"你"&&compositions()==0,1007);
            keyboard(VK_RSHIFT);down(VK_RSHIFT);keyboard(0);up(VK_RSHIFT);require(!chinese(),1008);
            keyboard(VK_RSHIFT);down(VK_RSHIFT);keyboard(0);up(VK_RSHIFT);require(chinese(),1009);
            if (scenario == L"status-writable-disjoint") {
                store->setReadOnly(true);
                require(SUCCEEDED(context->GetStatus(&status)) && (status.dwDynamicFlags & TF_SD_READONLY), 1137);
                // A host may deliver OnKeyDown without first probing the key.
                BOOL eaten = TRUE;
                require(SUCCEEDED(keys->OnKeyDown(context.Get(), 'S', flags('S', false), &eaten)) && !eaten, 1138);
                require(store->text == L"你" && compositions() == 0, 1139);
            }
        }
    } else if(scenario.starts_with(L"shift-")) {
        int side=scenario==L"shift-left"?VK_LSHIFT:VK_RSHIFT;
        keyboard(side);down(side);
        if(scenario==L"shift-enter"){keyboard(side,VK_RETURN);down(VK_RETURN);keyboard(side);up(VK_RETURN);}
        int proxyKey=scenario==L"shift-unknown"?0:scenario==L"shift-proxy-enter"?VK_RETURN:side;
        for(int i=0;i<3;i++){auto f=proxyKey?flags(proxyKey,i==2):0;require(PostMessageW(store->window,i==2?WM_KEYUP:WM_KEYDOWN,VK_PROCESSKEY,f),921);pump();}
        keyboard(0);up(side);
        bool blocked=scenario==L"shift-unknown"||scenario==L"shift-proxy-enter"||scenario==L"shift-enter";
        require(chinese()==blocked,922);require(store->text.empty(),923);
    } else if(scenario.starts_with(L"handoff-")) {
        keyboard(0);down('1');require(store->text==L"1"&&compositions()==1,930);
        require(SUCCEEDED(focus->OnSetFocus(nullptr,doc.Get())),931);require(compositions()==1,932);
        if(scenario==L"handoff-timeout") { require(SUCCEEDED(thread->SetFocus(nullptr)),933);Sleep(180);pump();require(compositions()==0,934); }
        else if(scenario==L"handoff-generation") {keys->OnSetFocus(FALSE);focus->OnSetFocus(doc.Get(),nullptr);require(compositions()==0,935);}
        else if(scenario==L"handoff-context") {
            ComPtr<Store> next;next.Attach(new Store);next->window=store->window;ComPtr<ITfContext> top;TfEditCookie c;
            require(SUCCEEDED(doc->CreateContext(client,0,next.Get(),&top,&c))&&SUCCEEDED(doc->Push(top.Get())),936);
            focus->OnSetFocus(doc.Get(),nullptr);require(compositions()==0,937);doc->Pop(0);
        } else if(scenario==L"handoff-different") {
            ComPtr<ITfDocumentMgr> other;thread->CreateDocumentMgr(&other);focus->OnSetFocus(other.Get(),nullptr);require(compositions()==0,938);
        } else {
            Sleep(10);require(SUCCEEDED(focus->OnSetFocus(doc.Get(),nullptr)),939);require(compositions()==1,940);
            down('2');down('3');require(store->text==L"123"&&compositions()==1,941);
            down(VK_RETURN);require(store->text==L"123"&&compositions()==0,942);
        }
    } else if(scenario==L"cmd-commit") {
        keyboard(0);for(int key:{'A','D','B'})down(key);require(store->text==L"adb",950);down(VK_RETURN);require(store->text==L"adb"&&compositions()==0,951);
    } else {
        store->text=L"回家";store->selection.acpStart=store->selection.acpEnd=0;
        if(scenario==L"word-readonly")store->readOnly=true;
        HWND savedWindow=store->window,password=nullptr;
        if(scenario==L"word-password") {password=CreateWindowW(L"EDIT",L"",WS_POPUP|ES_PASSWORD,-12000,-12000,200,30,nullptr,nullptr,wc.hInstance,nullptr);require(password!=nullptr,960);store->window=password;}
        for(int tap=0;tap<2;tap++) {
            keyboard(VK_LCONTROL);down(VK_LCONTROL);
            if(scenario==L"word-natural") {
                for(int i=0;i<2;i++){PostMessageW(store->window,WM_KEYDOWN,VK_PROCESSKEY,flags(VK_LCONTROL,false)|(LPARAM(1)<<30));pump();}
                Sleep(tap?125:60);
            }
            keyboard(0);up(VK_LCONTROL);
            if(tap==0&&scenario==L"word-natural")Sleep(361);
        }
        // The selection becomes available only after the last TSF key callback.
        store->selection.acpStart=0;store->selection.acpEnd=scenario==L"word-empty"?0:2;
        if(scenario==L"word-invalid")store->text=L"ab";
        if(scenario==L"word-stale")keys->OnSetFocus(FALSE);
        auto end=std::chrono::steady_clock::now()+std::chrono::milliseconds(1700);
        bool expected=scenario==L"word-deferred"||scenario==L"word-natural"||scenario==L"word-disjoint";
        while(std::chrono::steady_clock::now()<end){pump();if(expected&&panel()&&IsWindowVisible(panel()))break;Sleep(10);}
        require((panel()&&IsWindowVisible(panel()))==expected,961);
        if(expected){require(GetWindow(panel(),GW_OWNER)==savedWindow,962);store->externalCaret(2);pump();require(!IsWindowVisible(panel()),963);}
        require(store->text==(scenario==L"word-invalid"?L"ab":L"回家"),964);
        if(password){store->window=savedWindow;DestroyWindow(password);}
    }
    keyboard(0);require(SUCCEEDED(tip->Deactivate()),970);thread->SetFocus(nullptr);doc->Pop(TF_POPF_ALL);thread->Deactivate();DestroyWindow(store->window);if(passwordOwner)DestroyWindow(passwordOwner);
    std::printf("PASS %ls\n",scenario.c_str());return 0;
}
