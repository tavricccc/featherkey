#pragma once
#include "submission_store.h"
// Chooses candidates by key, wheel and click through the real candidate-list UI element.
template<class Press,class Pump>
void checkCandidates(bool candidateMouse,const std::wstring& sequence,const std::wstring& expected,
    const ComPtr<ITfThreadMgr>& thread,const ComPtr<Store>& first,const Press& press,const Pump& pump) {
   require(expected==L"9",1301);
   constexpr UINT pageSize=9;
   wchar_t root[32768]{};require(GetEnvironmentVariableW(L"LOCALAPPDATA",root,32768)>0,1302);
   const std::wstring profile=std::wstring(root)+L"\\Featherkey\\profile.ini";
   wchar_t interaction[32]{};GetPrivateProfileStringW(L"profile",L"interaction",L"windows",interaction,32,profile.c_str());
   const bool windows=std::wstring_view(interaction)==L"windows";
   const bool raw=GetPrivateProfileIntW(L"input",L"mixed_input",0,profile.c_str())!=0;
   ComPtr<ITfUIElementMgr> manager;require(SUCCEEDED(thread.As(&manager)),1303);
   auto row=[&]{ComPtr<IEnumTfUIElements> elements;ComPtr<ITfUIElement> element;ComPtr<ITfCandidateListUIElementBehavior> list;ULONG count=0;require(SUCCEEDED(manager->EnumUIElements(&elements)),1304);if(elements->Next(1,&element,&count)==S_OK&&count==1)require(SUCCEEDED(element.As(&list)),1305);return list;};
   auto count=[&]{auto list=row();UINT length=0;if(list)require(SUCCEEDED(list->GetCount(&length)),1306);return length;};
   auto word=[&](UINT at){auto list=row();BSTR text=nullptr;require(list&&SUCCEEDED(list->GetString(at,&text))&&text,1307);std::wstring value=text;SysFreeString(text);return value;};
   auto selection=[&]{auto list=row();UINT value=UINT_MAX;require(list&&SUCCEEDED(list->GetSelection(&value)),1308);return value;};
   auto wait=[&](auto ready, const char* stage="candidate state") {
   const auto deadline=std::chrono::steady_clock::now()+std::chrono::seconds(8);
   while(!ready()) {
     if(std::chrono::steady_clock::now()>=deadline) {
       std::printf("CANDIDATE_OPTIONS timeout stage=%s count=%u composing=%d text=%s\n",stage,count(),first->composing,utf8(first->text).c_str());
       require(false,1309);
     }
     MSG message{};
     while(PeekMessageW(&message,nullptr,0,0,PM_REMOVE)) DispatchMessageW(&message);
     if(!ready()) MsgWaitForMultipleObjects(0,nullptr,FALSE,10,QS_ALLINPUT);
   }
   };
   auto clear=[&]{for(int n=0;n<4&&(first->composing||row());++n){require(press(VK_ESCAPE),1310);pump();}wait([&]{return !first->composing&&!row();});};
   auto open=[&] {
   for(wchar_t key:sequence) require(press(key),1311);
   wait([&]{return first->composing;},"start composition");
   require(press(VK_DOWN),1312);
   wait([&]{return count()==pageSize;},"open a candidate page");
   };
   auto nativeWindow=[] {
   HWND window=nullptr;EnumThreadWindows(GetCurrentThreadId(),[](HWND h,LPARAM p)->BOOL{wchar_t name[64]{};GetClassNameW(h,name,64);if(std::wstring_view(name)==L"ShanjieRustCandidates")*reinterpret_cast<HWND*>(p)=h;return TRUE;},reinterpret_cast<LPARAM>(&window));
   require(window&&IsWindowVisible(window),1313);
   return window;
   };
   if(candidateMouse) {
   auto wheel=[&](short delta) {
     SendMessageW(nativeWindow(),WM_MOUSEWHEEL,MAKEWPARAM(0,delta),0);
   };
   for(const wchar_t* layout:{L"vertical",L"horizontal"}) {
     const bool vertical=std::wstring_view(layout)==L"vertical";
     clear();
     require(WritePrivateProfileStringW(L"candidates",L"layout",layout,profile.c_str())
       && WritePrivateProfileStringW(L"engine",L"prediction",L"0",profile.c_str()),1343);
     localNotify(L"Shanjie.ProfileChanged.v2");
     pump();
     open();
     const auto firstWord=word(0);
     const auto composing=first->text;
     wheel(WHEEL_DELTA);
     pump();
     require(count()==pageSize&&word(0)==firstWord&&selection()==0,1344);
     if(!vertical) {
       wheel(-WHEEL_DELTA);
       wait([&]{return count()==pageSize&&word(0)!=firstWord&&selection()==0;},"mouse wheel pages the collapsed list");
       wheel(WHEEL_DELTA);
       wait([&]{return count()==pageSize&&word(0)==firstWord&&selection()==0;},"mouse wheel returns to the first page");
     }
     // Upstream scheme 1 expands a vertical list into three columns; a horizontal one stays a row.
     if(vertical) {
       require(press(VK_RIGHT),1345);
       wait([&]{return count()>2*pageSize;},"expand the candidate list");
       require(press(VK_DOWN),1346);
       const UINT offset=1;
       wait([&]{return selection()==offset;},"move the expanded selection");
       {
         wheel(-WHEEL_DELTA);
         wait([&]{return selection()!=offset;},"roll down in the expanded vertical list");
         const auto afterDown=selection();
         wheel(WHEEL_DELTA);
         wait([&]{return selection()!=afterDown;},"roll up in the expanded vertical list");
         std::printf("CANDIDATE_MOUSE vertical expanded: candidate %u -> %u -> %u\n",offset+1,afterDown+1,selection()+1);
         require(count()>2*pageSize&&afterDown==offset+1&&selection()==offset,1350);
         wheel(WHEEL_DELTA);
         wait([&]{return selection()==0;},"roll up to the first candidate");
         wheel(WHEEL_DELTA);
         pump();
         require(count()>2*pageSize&&selection()==0,1351);
         for(UINT index=1;index<=pageSize;++index) {
           wheel(-WHEEL_DELTA);
           wait([&]{return count()>2*pageSize&&selection()==index;},"vertical wheel follows candidate order into the next column");
         }
         wheel(WHEEL_DELTA);
         wait([&]{return count()>2*pageSize&&selection()==pageSize-1;},"vertical wheel returns to the previous column");
       }
     }
     require(first->text==composing,1347);

     if(vertical) {
       clear();
       const auto prefix=first->text;
       open();
       for(UINT index=1;index<pageSize;++index) {
         wheel(-WHEEL_DELTA);
         wait([&]{return count()==pageSize&&word(0)==firstWord&&selection()==index;},"wheel advances one candidate in the collapsed vertical list");
       }
       wheel(-WHEEL_DELTA);
       wait([&]{return count()==pageSize&&word(0)!=firstWord&&selection()==0;},"vertical wheel advances to the next page");
       const auto secondWord=word(0);
       wheel(WHEEL_DELTA);
       wait([&]{return count()==pageSize&&word(0)==firstWord&&selection()==pageSize-1;},"vertical wheel returns to the last candidate of the first page");
       wheel(-WHEEL_DELTA);
       wait([&]{return count()==pageSize&&word(0)==secondWord;},"open the second page for a mouse pick");
       const auto window=nativeWindow();
       RECT clientRect{};
       require(GetClientRect(window,&clientRect),1348);
       // The candidate starts 12 DIPs below the shadow plus a 5 DIP inset.
       const auto point=MAKELPARAM(clientRect.right/2,MulDiv(29,GetDpiForWindow(window),96));
       SendMessageW(window,WM_LBUTTONDOWN,MK_LBUTTON,point);
       SendMessageW(window,WM_LBUTTONUP,0,point);
       wait([&]{return !row()&&first->text==prefix+secondWord;},"pick from the page reached by the wheel");
       require(press(VK_RETURN),1349);
       wait([&]{return !first->composing;},"commit the mouse-picked candidate");
     }
     std::printf("CANDIDATE_MOUSE PASS layout=%s\n",utf8(layout).c_str());

     clear();
     const auto prefix=first->text;
     require(WritePrivateProfileStringW(L"engine",L"prediction",L"1",profile.c_str()),1352);
     localNotify(L"Shanjie.ProfileChanged.v2");
     pump();
     for(wchar_t key:{L'S',L'U',L'3'})require(press(key),1353);
     wait([&]{return count()>5&&first->text==prefix+L"你";},"show predictions for 你 without Tab");
     wheel(-WHEEL_DELTA);
     pump();
     require(count()>5&&selection()==0&&first->text==prefix+L"你",1354);
     for(UINT index=1;index<=5;++index) {
       wheel(-WHEEL_DELTA);
       wait([&]{return count()>5&&selection()==index;},"wheel advances one prediction, including into the next row");
     }
     wheel(WHEEL_DELTA);
     wait([&]{return count()>5&&selection()==4;},"wheel returns to the preceding prediction");
     const auto prediction=word(selection());
     require(first->text==prefix+L"你"&&press(VK_RETURN),1355);
     wait([&]{return first->text==prefix+prediction;},"Enter chooses the prediction reached by wheel");
     if(first->composing)require(press(VK_RETURN),1356);
     wait([&]{return !first->composing&&first->text==prefix+prediction;},"commit the wheel-selected prediction");
     std::printf("CANDIDATE_MOUSE PREDICTION PASS layout=%s word=%s\n",utf8(layout).c_str(),utf8(prediction).c_str());
   }
   clear();
   } else for(const wchar_t* layout:{L"vertical",L"horizontal"}) {
   clear();std::printf("CANDIDATE_OPTIONS BEGIN layout=%s interaction=%s\n",utf8(layout).c_str(),utf8(interaction).c_str());
   const bool vertical=std::wstring_view(layout)==L"vertical";
   require(WritePrivateProfileStringW(L"candidates",L"layout",layout,profile.c_str()),1315);localNotify(L"Shanjie.ProfileChanged.v2");pump();
   open();std::vector<std::wstring> words;for(UINT page=0;page<3;++page){require(count()==pageSize,1316);for(UINT i=0;i<pageSize;++i)words.push_back(word(i));if(page<2){require(press(VK_NEXT),1317);wait([&]{return count()==pageSize&&word(0)!=words[page*pageSize];});}}
   require(press(VK_PRIOR),1318);wait([&]{return count()==pageSize&&word(0)==words[pageSize];});require(press(VK_PRIOR),1319);wait([&]{return count()==pageSize&&word(0)==words[0];});
   // shanjie_engine_page: a vertical scheme 1 list wraps at the ends; other lists stay on the first page.
   require(press(VK_PRIOR),1338);
   if(windows&&vertical) {
     wait([&]{return count()>0&&word(0)!=words[0];},"wrap back from first page");
     require(press(VK_NEXT),1339);
     wait([&]{return count()==pageSize&&word(0)==words[0];},"wrap to first page");
   } else {
     pump();require(count()==pageSize&&word(0)==words[0],1339);
   }
   if(!windows&&vertical) {
     // Upstream scheme 0 vertical list: Space selects the next candidate.
     require(press(VK_SPACE),1320);wait([&]{return count()==pageSize&&word(0)==words[0]&&selection()==1;},"Space selects the next candidate");
     require(press(VK_UP),1321);wait([&]{return selection()==0;});
   } else {
     require(press(VK_SPACE),1320);wait([&]{return count()==pageSize&&word(0)==words[pageSize];});require(press(VK_PRIOR),1321);wait([&]{return count()==pageSize&&word(0)==words[0];});
   }
   require(press(VK_RIGHT),1322);pump();
   if(windows&&vertical) {
     // Rule 8m with vertical expansion: → (and Tab) opens three columns; → then moves one column.
     wait([&]{return count()>=3*pageSize&&selection()==0;});
     require(press(VK_RIGHT),1329);wait([&]{return selection()==pageSize;});require(press(VK_DOWN),1330);wait([&]{return selection()==pageSize+1;});
     clear();
     open();
     require(press(VK_TAB),1340);
     wait([&]{return count()>=3*pageSize&&selection()==0;},"Tab expands a Windows candidate list");
   } else {
     require(count()==pageSize&&selection()==1&&word(0)==words[0],1323);
     if(!windows){require(!press(VK_TAB),1326);wait([&]{return !row();});}
   }
   for(UINT nine:{UINT('9'),UINT(VK_NUMPAD9)}) {
     clear();
     const auto prefix=first->text;
     open();
     if(nine==VK_NUMPAD9) {
       require(press(VK_NEXT),1341);
       wait([&]{return count()==pageSize&&word(0)==words[pageSize];},"open second page for keypad nine");
     }
     const auto picked=word(pageSize-1);
     require(picked==words[nine==VK_NUMPAD9?2*pageSize-1:pageSize-1],1342);
     require(press(nine),1333);
     wait([&]{return !row()&&first->text==prefix+picked;},"select the last candidate of the page");
     require(first->composing&&press(VK_RETURN),1334);
     wait([&]{return !first->composing&&first->text==prefix+picked;},"commit selected word");
   }
   if(raw){const auto prefix=first->text;for(UINT key:{UINT('3'),UINT(VK_OEM_PERIOD),UINT('1'),UINT('4')})require(press(key),1335);require(press(VK_RETURN),1336);wait([&]{return !first->composing;});require(first->text==prefix+L"3.14",1337);}
   std::printf("CANDIDATE_OPTIONS PASS layout=%s\n",utf8(layout).c_str());
   }
}
