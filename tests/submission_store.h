#pragma once
#include <cwctype>
#include <deque>
#include <fstream>
#include <string>
std::string utf8(const std::wstring& value);
// Exercises the real Windows TSF context and edit locks without registration or
// opening a window by default. --visual also exercises deferred layout and
// leaves an interactive candidate window open for inspection.
#include <windows.h>
#include <msctf.h>
#include <textstor.h>
#include <initguid.h>
#include <inputscope.h>
#include <psapi.h>
#include <wrl/client.h>
#include <wrl/implements.h>
#include <algorithm>
#include <chrono>
#include <cstdio>
#include <string>
#include <thread>
#include <vector>
#include "identity.h"
using Microsoft::WRL::ComPtr;
#include "thread_proxy.h"
#include "local_notify.h"
class EditProbe final : public Microsoft::WRL::RuntimeClass<
    Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::ClassicCom>, ITfEditSession> {
public:
    unsigned calls=0;
    HRESULT STDMETHODCALLTYPE DoEditSession(TfEditCookie) override { ++calls; return S_OK; }
};
class Store final : public ITextStoreACP, public ITfContextOwnerCompositionSink {
    long refs_ = 1;
    ComPtr<ITextStoreACPSink> sink_;
    bool scopeRequested_ = false;
public:
    bool composing=false; unsigned earlyWrites=0,starts=0,ends=0; std::wstring endedText;
    // Lock grants so far, and the grant in which the last composition started or ended.
    unsigned locks=0,startLock=0,endLock=0;
    HRESULT STDMETHODCALLTYPE OnStartComposition(ITfCompositionView* view,BOOL* accepted) override { composing=true; ++starts; startLock=locks; *accepted=TRUE; GUID owner{}; view->GetOwnerClsid(&owner); std::printf("EVENT composition_start owner=%08lx\n",owner.Data1); return S_OK; }
    HRESULT STDMETHODCALLTYPE OnUpdateComposition(ITfCompositionView*,ITfRange*) override { std::puts("EVENT composition_update"); return S_OK; }
    HRESULT STDMETHODCALLTYPE OnEndComposition(ITfCompositionView* view) override { composing=false; ++ends; endLock=locks; ComPtr<ITfRange> range; ComPtr<ITfRangeACP> acp; LONG at=0,length=0; GUID owner{}; view->GetOwnerClsid(&owner); if(SUCCEEDED(view->GetRange(&range)) && SUCCEEDED(range.As(&acp)) && SUCCEEDED(acp->GetExtent(&at,&length)) && at>=0 && length>=0 && at+length<=(LONG)text.size()) { auto part=text.substr(at,length); endedText+=part; std::printf("EVENT composition_end owner=%08lx at=%ld length=%ld text=%s\n",owner.Data1,at,length,utf8(part).c_str()); } else std::puts("EVENT composition_end range_unavailable"); return S_OK; }
    std::wstring text;
    HWND window = nullptr;
    RECT screenBounds{};
    bool layoutReady = false;
    bool deferAsync=false, traceLocks=false;
    bool failNextSetText=false, rejectNextAsync=false, rejectSync=false, rejectContextRead=false, windowless=false;
    unsigned refusedSync=0, deferredWrites=0, refusedContext=0, refusedWindow=0, hostTabs=0;
    std::deque<DWORD> delayedLocks;
    void grantDelayed() { deferAsync=false; while(!delayedLocks.empty()) {DWORD flags=delayedLocks.front();delayedLocks.pop_front();requireGrant(flags);} }
    void requireGrant(DWORD flags) {++locks;if(!sink_ || FAILED(sink_->OnLockGranted(flags))) {std::puts("DELAYED_LOCK_FAILED");ExitProcess(120);} }
    void layoutChanged() { if (sink_) sink_->OnLayoutChange(TS_LC_CHANGE,1); }
    void externalCaret(LONG at) { selection.acpStart = selection.acpEnd = at; if (sink_) sink_->OnSelectionChange(); }
    TS_SELECTION_ACP selection{0,0,{TS_AE_NONE,FALSE}};
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID iid, void** out) override { *out=nullptr; if(iid==IID_IUnknown||iid==IID_ITextStoreACP) *out=static_cast<ITextStoreACP*>(this); else if(iid==IID_ITfContextOwnerCompositionSink) *out=static_cast<ITfContextOwnerCompositionSink*>(this); else return E_NOINTERFACE; AddRef(); return S_OK; }
    ULONG STDMETHODCALLTYPE AddRef() override { return InterlockedIncrement(&refs_); }
    ULONG STDMETHODCALLTYPE Release() override { auto n = InterlockedDecrement(&refs_); if (!n) delete this; return n; }
    HRESULT STDMETHODCALLTYPE AdviseSink(REFIID iid, IUnknown* sink, DWORD) override { if (iid != IID_ITextStoreACPSink) return E_NOINTERFACE; return sink->QueryInterface(IID_PPV_ARGS(&sink_)); }
    HRESULT STDMETHODCALLTYPE UnadviseSink(IUnknown*) override { sink_.Reset(); return S_OK; }
    HRESULT STDMETHODCALLTYPE RequestLock(DWORD flags, HRESULT* result) override {
        if (!sink_) return E_FAIL;
        if (rejectSync && (flags&TS_LF_SYNC) && (flags&TS_LF_READWRITE)==TS_LF_READWRITE) { ++refusedSync; *result=TS_E_SYNCHRONOUS; }
        else if (rejectNextAsync && !(flags&TS_LF_SYNC)) { rejectNextAsync=false; *result=E_FAIL; }
        else if (deferAsync && !(flags&TS_LF_SYNC)) { deferredWrites+=(flags&TS_LF_READWRITE)==TS_LF_READWRITE; delayedLocks.push_back(flags); *result=TS_S_ASYNC; }
        else { ++locks; *result=sink_->OnLockGranted(flags); }
        if (traceLocks) std::printf("STORE lock_flags=%08lx outer=00000000 session=%08lx\n",flags,(unsigned long)*result);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetStatus(TS_STATUS* out) override { *out = {0,0}; return S_OK; }
    HRESULT STDMETHODCALLTYPE QueryInsert(LONG start, LONG end, ULONG, LONG* a, LONG* b) override { *a = start; *b = end; return S_OK; }
    HRESULT STDMETHODCALLTYPE GetSelection(ULONG, ULONG count, TS_SELECTION_ACP* out, ULONG* fetched) override {
        if (rejectContextRead && count) {
            rejectContextRead = false;
            ++refusedContext;
            *fetched = 0;
            return E_FAIL;
        }
        *fetched = count ? 1 : 0;
        if (count) *out = selection;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE SetSelection(ULONG count, const TS_SELECTION_ACP* value) override { if (count != 1) return E_INVALIDARG; selection = *value; return S_OK; }
    HRESULT STDMETHODCALLTYPE GetText(LONG start, LONG end, WCHAR* plain, ULONG capacity, ULONG* count, TS_RUNINFO* runs, ULONG runCapacity, ULONG* runCount, LONG* next) override {
        if (end == -1) end = (LONG)text.size(); if (start < 0 || end < start || end > (LONG)text.size()) return TS_E_INVALIDPOS;
        *count = std::min<ULONG>(capacity,end-start); if (*count) std::copy_n(text.data()+start,*count,plain);
        *runCount = runCapacity ? 1 : 0; if (runCapacity) runs[0] = {*count,TS_RT_PLAIN}; *next = start + *count; return S_OK;
    }
    HRESULT STDMETHODCALLTYPE SetText(DWORD, LONG start, LONG end, const WCHAR* value, ULONG count, TS_TEXTCHANGE* change) override {
        if(failNextSetText) {failNextSetText=false;std::puts("FAULT retirement SetText E_FAIL");return E_FAIL;}
        if (start < 0 || end < start || end > (LONG)text.size()) return TS_E_INVALIDPOS;
        if(count && !composing) ++earlyWrites; std::printf("EVENT set_text composing=%d start=%ld end=%ld length=%lu\n",composing,start,end,count);
        text.replace(start,end-start,value,count); *change = {start,end,start+(LONG)count};
        if (window) InvalidateRect(window,nullptr,TRUE);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetFormattedText(LONG,LONG,IDataObject**) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE GetEmbedded(LONG,REFGUID,REFIID,IUnknown**) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE QueryInsertEmbedded(const GUID*,const FORMATETC*,BOOL* out) override { *out = FALSE; return S_OK; }
    HRESULT STDMETHODCALLTYPE InsertEmbedded(DWORD,LONG,LONG,IDataObject*,TS_TEXTCHANGE*) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE InsertTextAtSelection(DWORD flags,const WCHAR* value,ULONG count,LONG* start,LONG* end,TS_TEXTCHANGE* change) override {
        if (start) *start = selection.acpStart; if (end) *end = selection.acpEnd;
        if (flags & TS_IAS_QUERYONLY) return S_OK;
        auto hr = SetText(0,selection.acpStart,selection.acpEnd,value,count,change);
        selection.acpStart = selection.acpEnd = change->acpNewEnd;
        if (end) *end = change->acpNewEnd; return hr;
    }
    HRESULT STDMETHODCALLTYPE InsertEmbeddedAtSelection(DWORD,IDataObject*,LONG*,LONG*,TS_TEXTCHANGE*) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE RequestSupportedAttrs(DWORD, ULONG count, const TS_ATTRID* ids) override {
        scopeRequested_ = count && std::find(ids, ids + count, GUID_PROP_INPUTSCOPE) != ids + count;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE RequestAttrsAtPosition(LONG, ULONG count, const TS_ATTRID* ids, DWORD flags) override {
        return RequestSupportedAttrs(flags, count, ids);
    }
    HRESULT STDMETHODCALLTYPE RequestAttrsTransitioningAtPosition(LONG,ULONG,const TS_ATTRID*,DWORD) override { return S_OK; }
    HRESULT STDMETHODCALLTYPE FindNextAttrTransition(LONG,LONG halt,ULONG,const TS_ATTRID*,DWORD,LONG* next,BOOL* found,LONG* offset) override { *next = halt; *found = FALSE; *offset = 0; return S_OK; }
    HRESULT STDMETHODCALLTYPE RetrieveRequestedAttrs(ULONG capacity, TS_ATTRVAL* out, ULONG* fetched) override {
        *fetched = 0;
        if (capacity && scopeRequested_) {
            // Report an ordinary field explicitly so learning scenarios reach the learning lock.
            out[0] = {};
            out[0].idAttr = GUID_PROP_INPUTSCOPE;
            out[0].varValue.vt = VT_EMPTY;
            *fetched = 1;
            scopeRequested_ = false;
        }
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetEndACP(LONG* out) override { *out = (LONG)text.size(); return S_OK; }
    HRESULT STDMETHODCALLTYPE GetActiveView(TsViewCookie* out) override { *out = 1; return S_OK; }
    HRESULT STDMETHODCALLTYPE GetACPFromPoint(TsViewCookie,const POINT*,DWORD,LONG*) override { return TS_E_NOLAYOUT; }
    HRESULT STDMETHODCALLTYPE GetTextExt(TsViewCookie,LONG start,LONG,RECT* out,BOOL* clipped) override {
        if (!layoutReady || !window) return TS_E_NOLAYOUT;
        POINT point{24 + start * 24,80}; ClientToScreen(window,&point);
        *out = {point.x,point.y,point.x+1,point.y+26}; *clipped = FALSE; return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetScreenExt(TsViewCookie,RECT* out) override { *out=screenBounds; return S_OK; }
    HRESULT STDMETHODCALLTYPE GetWnd(TsViewCookie,HWND* out) override {
        *out=window;
        if (windowless) { ++refusedWindow; return E_FAIL; }
        return S_OK;
    }
};
class StyledRanges final : public Microsoft::WRL::RuntimeClass<Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::ClassicCom>,ITfEditSession> {
    ITfContext* context_;
    TfGuidAtom atom_;
public:
    std::vector<std::pair<LONG,LONG>> ranges;
    StyledRanges(ITfContext* context,TfGuidAtom atom):context_(context),atom_(atom) {}
    HRESULT STDMETHODCALLTYPE DoEditSession(TfEditCookie cookie) override {
        ComPtr<ITfProperty> property;
        auto hr=context_->GetProperty(GUID_PROP_ATTRIBUTE,&property);
        if(FAILED(hr))return hr;
        ComPtr<IEnumTfRanges> items;
        hr=property->EnumRanges(cookie,&items,nullptr);
        if(FAILED(hr))return hr;
        ComPtr<ITfRange> item;ULONG fetched=0;
        while(items->Next(1,&item,&fetched)==S_OK && fetched==1) {
            VARIANT attribute{};hr=property->GetValue(cookie,item.Get(),&attribute);
            bool ours=SUCCEEDED(hr)&&attribute.vt==VT_I4&&static_cast<TfGuidAtom>(attribute.lVal)==atom_;
            VariantClear(&attribute);
            if(ours) {
                LONG start=0,length=0;ComPtr<ITfRangeACP> acp;
                if(FAILED(hr=item.As(&acp))||FAILED(hr=acp->GetExtent(&start,&length)))return hr;
                ranges.emplace_back(start,length);
            }
            item.Reset();
        }
        return S_OK;
    }
};
#include <cstdlib>
#include "shanjie.h"
void require(bool condition,int check) { if(!condition) { std::printf("PROBE_SETUP_FAIL=%d\n",check); std::fflush(stdout); ExitProcess(check); } }
std::string utf8(const std::wstring& value) { if(value.empty()) return {}; int count=WideCharToMultiByte(CP_UTF8,0,value.data(),(int)value.size(),nullptr,0,nullptr,nullptr); std::string out(count,'\0'); WideCharToMultiByte(CP_UTF8,0,value.data(),(int)value.size(),out.data(),count,nullptr,nullptr); return out; }
struct KeyboardRestore { BYTE previous[256]{}; KeyboardRestore(){require(GetKeyboardState(previous),101);} ~KeyboardRestore(){SetKeyboardState(previous);} };
void keyboardState(bool caps,bool shift) {
 // Initialize the input queue's individual-key cache before setting the fixture.
 for(int key:{VK_LWIN,VK_RWIN,VK_CONTROL,VK_MENU,VK_SHIFT,VK_CAPITAL})GetKeyState(key);
 BYTE state[256]{};state[VK_CAPITAL]=caps?1:0;state[VK_SHIFT]=shift?0x80:0;state[VK_LSHIFT]=shift?0x80:0;
 require(SetKeyboardState(state),102);require(((GetKeyState(VK_CAPITAL)&1)!=0)==caps,103);
}
