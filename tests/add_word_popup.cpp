// Real TSF/edit-lock regression on a private desktop; no registration or desktop input.
#define wmain previous_smoke_main
#include "tsf_smoke.cpp"
#undef wmain
#include <fstream>
#include <filesystem>
void pump() { MSG m; while(PeekMessageW(&m,nullptr,0,0,PM_REMOVE)) { TranslateMessage(&m); DispatchMessageW(&m); } }
#include "support/word_popup.h"
int wmain(int argc,wchar_t** argv) {
    require(argc==3,701);
    wchar_t headless[2]{}; require(GetEnvironmentVariableW(L"SHANJIE_HEADLESS",headless,2)==1&&headless[0]==L'1',702);
    auto desktopName=L"Shanjie.AddWord."+std::to_wstring(GetCurrentProcessId());
    auto desktop=CreateDesktopW(desktopName.c_str(),nullptr,nullptr,0,GENERIC_ALL,nullptr);
    require(desktop!=nullptr&&SetThreadDesktop(desktop),703);
    std::puts("PRIVATE DESKTOP ready (never switched)");std::fflush(stdout);
    require(SUCCEEDED(CoInitializeEx(nullptr,COINIT_APARTMENTTHREADED)),704);
    auto dll=LoadLibraryW(argv[1]);require(dll!=nullptr,705);
    auto get=(HRESULT(WINAPI*)(REFCLSID,REFIID,void**))GetProcAddress(dll,"DllGetClassObject"); require(get!=nullptr,706);
    ComPtr<IClassFactory> factory;require(SUCCEEDED(get(ServiceId,IID_PPV_ARGS(&factory))),707);
    ComPtr<ITfTextInputProcessorEx> tip;require(SUCCEEDED(factory->CreateInstance(nullptr,IID_PPV_ARGS(&tip))),708);
    ComPtr<ITfThreadMgr> thread;require(SUCCEEDED(CoCreateInstance(CLSID_TF_ThreadMgr,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&thread))),709);
    ComPtr<ITfThreadMgrEx> extended;thread.As(&extended); TfClientId client;
    require(SUCCEEDED(extended->ActivateEx(&client,TF_TMAE_NOACTIVATETIP|TF_TMAE_NOACTIVATEKEYBOARDLAYOUT)),710);
    ComPtr<ITfDocumentMgr> doc;require(SUCCEEDED(thread->CreateDocumentMgr(&doc)),711);
    ComPtr<Store> store;store.Attach(new Store);
    WNDCLASSW wc{};wc.lpfnWndProc=DefWindowProcW;wc.hInstance=GetModuleHandleW(nullptr);wc.lpszClassName=L"ShanjiePrivateTest";RegisterClassW(&wc);
    store->window=CreateWindowW(wc.lpszClassName,L"Offscreen fixture",WS_OVERLAPPEDWINDOW,-12000,-12000,900,500,nullptr,nullptr,wc.hInstance,nullptr);
    require(store->window!=nullptr,712);store->layoutReady=true;ShowWindow(store->window,SW_SHOWNOACTIVATE);
    ComPtr<ITfContext> context;TfEditCookie cookie;
    require(SUCCEEDED(doc->CreateContext(client,0,store.Get(),&context,&cookie))&&SUCCEEDED(doc->Push(context.Get()))&&SUCCEEDED(thread->SetFocus(doc.Get())),713);
    ComPtr<ITfClientId> ids;thread.As(&ids);TfClientId serviceClient;require(SUCCEEDED(ids->GetClientId(ServiceId,&serviceClient)),714);
    ComPtr<ThreadProxy> proxy;proxy.Attach(new ThreadProxy(thread.Get(),true));
    require(SUCCEEDED(tip->ActivateEx(proxy.Get(),serviceClient,TF_TMAE_UIELEMENTENABLEDONLY)),715);
    ComPtr<ITfKeyEventSink> keys;tip.As(&keys);
    ComPtr<ITfCompartmentMgr> compartments;proxy.As(&compartments);ComPtr<ITfCompartment> mode;compartments->GetCompartment(GUID_COMPARTMENT_KEYBOARD_OPENCLOSE,&mode);
    auto chinese=[&]{VARIANT v{};require(SUCCEEDED(mode->GetValue(&v)),716);bool on=v.vt==VT_I4&&v.lVal;VariantClear(&v);return on;};
    auto setChinese=[&]{VARIANT v{};v.vt=VT_I4;v.lVal=1;require(SUCCEEDED(mode->SetValue(serviceClient,&v)),717);};
    auto keyboard=[&](int held,int extra=0){ for(int k:{VK_SHIFT,VK_LSHIFT,VK_RSHIFT,VK_CONTROL,VK_LCONTROL,VK_RCONTROL,VK_RETURN,VK_LWIN,VK_RWIN,VK_MENU})GetKeyState(k);BYTE state[256]{};if(held)state[held]=0x80;if(held==VK_RSHIFT)state[VK_SHIFT]=0x80;if(held==VK_LCONTROL)state[VK_CONTROL]=0x80;if(extra)state[extra]=0x80;require(SetKeyboardState(state),718);};
    auto flags=[](int vk,bool up){return LPARAM(1)|(LPARAM(MapVirtualKeyW(vk==VK_SHIFT?VK_RSHIFT:vk,MAPVK_VK_TO_VSC))<<16)|(up?(LPARAM(3)<<30):0);};
    auto down=[&](int vk,bool test=true){BOOL eaten=FALSE,t=TRUE;auto f=flags(vk,false);if(test)require(SUCCEEDED(keys->OnTestKeyDown(context.Get(),vk,f,&t)),719);if(t)require(SUCCEEDED(keys->OnKeyDown(context.Get(),vk,f,&eaten)),720);};
    auto up=[&](int vk){BOOL e=FALSE;auto f=flags(vk,true);require(SUCCEEDED(keys->OnTestKeyUp(context.Get(),vk,f,&e)),721);require(SUCCEEDED(keys->OnKeyUp(context.Get(),vk,f,&e)),722);};
    for(int scenario=0;scenario<7;scenario++) {
        setChinese();keyboard(VK_RSHIFT,scenario==5?VK_RETURN:0);down(VK_SHIFT);
        if(scenario==0){keyboard(VK_RSHIFT,VK_RETURN);down(VK_RETURN);keyboard(VK_RSHIFT);up(VK_RETURN);}
        if(scenario==1){keyboard(VK_RSHIFT,VK_RETURN);down(VK_RETURN,false);keyboard(VK_RSHIFT);up(VK_RETURN);}
        if(scenario==2){keyboard(VK_RSHIFT);up(VK_RETURN);}
        if(scenario==3){PostMessageW(store->window,WM_KEYDOWN,VK_RETURN,flags(VK_RETURN,false));PostMessageW(store->window,WM_KEYUP,VK_RETURN,flags(VK_RETURN,true));pump();}
        if(scenario==4){keys->OnSetFocus(FALSE);}
        keyboard(0);up(VK_SHIFT);
        require(chinese()==(scenario!=6),723+scenario);
        require(store->text.empty(),731);std::printf("PASS Shift scenario %d\n",scenario);
    }
    setChinese();keyboard(0);store->text=L"回家";store->selection.acpStart=0;store->selection.acpEnd=2;
    auto doubleCtrl=[&]{for(int i=0;i<2;i++){keyboard(VK_LCONTROL);down(VK_CONTROL);keyboard(0);up(VK_CONTROL);}};
    // Only this process's popup: an installed Shanjie on the same desktop has popups of the same class.
    auto panel=[&]{HWND window=nullptr;while((window=FindWindowExW(nullptr,window,L"Shanjie.AddWord.Popup.v1",nullptr))){DWORD pid=0;GetWindowThreadProcessId(window,&pid);if(pid==GetCurrentProcessId())return window;}return HWND{};};
    auto wait=[&](auto predicate,int check){auto until=std::chrono::steady_clock::now()+std::chrono::seconds(12);while(!predicate()){
        if(std::chrono::steady_clock::now()>=until){auto p=panel();std::printf("WAIT %d: popup %s\n",check,p&&IsWindowVisible(p)?"shown":"hidden");std::fflush(stdout);}
        require(std::chrono::steady_clock::now()<until,check);pump();Sleep(10);}};
    HWND focus=GetFocus();doubleCtrl();wait([&]{auto p=panel();return p&&IsWindowVisible(p);},740);
    auto popup=panel();require(GetWindow(popup,GW_OWNER)==store->window&&GetFocus()==focus,741);
    require((GetWindowLongW(popup,GWL_EXSTYLE)&(WS_EX_NOACTIVATE|WS_EX_TOOLWINDOW))==(WS_EX_NOACTIVATE|WS_EX_TOOLWINDOW),742);
    using namespace word_popup;
    wait([&]{return text(popup,Reading).find(L"ㄏ")!=std::wstring::npos || !IsWindowVisible(popup);},743);
    require(IsWindowVisible(popup),755);
    wait([&]{return query(popup,Builtin)==Exact;},756);
    require(query(popup,Model)==Present,757);
    wchar_t model[128]{};
    GetEnvironmentVariableW(L"SHANJIE_TEST_POPUP_MODEL",model,128);
    require(text(popup,ModelId)==model,763);
    require(text(popup,AddLabel)==L"仍要加入" && text(popup,Detail).find(L"內建詞庫已有此詞")!=std::wstring::npos,758);
    keyboard(VK_LCONTROL);down('A');keyboard(0);
    int sequence[]={'C','J','O','6','R','U','8',VK_SPACE};for(int vk:sequence)down(vk);
    wait([&]{return text(popup,Reading)==L"ㄏㄨㄟˊ-ㄐㄧㄚ-";},744);
    // A quick Enter must wait for the edited reading and prompt on a duplicate.
    down(VK_RETURN);
    wait([&]{return query(popup,Builtin)==Exact && text(popup,AddLabel)==L"仍要加入";},761);
    require(IsWindowVisible(popup),762);down(VK_RETURN);wait([&]{return !IsWindowVisible(popup);},745);
    require(store->text==L"回家"&&store->selection.acpStart==0&&store->selection.acpEnd==2,746);
    wchar_t local[32768];
    GetEnvironmentVariableW(L"LOCALAPPDATA",local,32768);
    auto folder=(std::filesystem::path(local)/L"Featherkey").make_preferred();
    // The isolated result directory plus a hashed dictionary name can exceed MAX_PATH.
    const auto& path=folder.native();
    if(!path.starts_with(LR"(\\?\)")){
        folder=path.starts_with(LR"(\\)") ? LR"(\\?\UNC\)" + path.substr(2) : LR"(\\?\)" + path;
    }
    // Hiding the popup precedes the asynchronous dictionary write.
    wait([&]{
        for(const auto& file:std::filesystem::directory_iterator(folder)){
            if(!file.path().filename().native().starts_with(L"dictionary-")) continue;
            std::ifstream in(file.path(),std::ios::binary);
            const std::string contents((std::istreambuf_iterator<char>(in)),{});
            if(contents.find("ㄏㄨㄟˊ-ㄐㄧㄚ\t回家")!=std::string::npos) return true;
        }
        return false;
    },747);
    doubleCtrl();wait([&]{return panel()&&IsWindowVisible(panel());},748);down(VK_ESCAPE);wait([&]{return !IsWindowVisible(panel());},749);
    store->text=L"龘龘龘龘龘龘龘龘";store->selection.acpStart=0;store->selection.acpEnd=8;
    doubleCtrl();wait([&]{return panel()&&IsWindowVisible(panel())&&query(panel(),Model)==Absent;},764);
    require(query(panel(),Builtin)==Absent,765);down(VK_ESCAPE);wait([&]{return !IsWindowVisible(panel());},766);
    store->text=L"回家";store->selection.acpStart=0;store->selection.acpEnd=2;
    doubleCtrl();wait([&]{return panel()&&IsWindowVisible(panel());},750);store->externalCaret(2);wait([&]{return !IsWindowVisible(panel());},751);
    // Read-only content goes to the word helper, which reads the selection through UI Automation on this desktop, so
    // it can see whatever the user has selected; tsf_compat checks read-only and password fields on a private desktop.
    require(SUCCEEDED(tip->Deactivate()),754);thread->SetFocus(nullptr);doc->Pop(TF_POPF_ALL);thread->Deactivate();
    std::puts("PASS real TSF Shift, owned add-word popup, manual readings, save, selection preservation, Esc and stale selection");return 0;
}
