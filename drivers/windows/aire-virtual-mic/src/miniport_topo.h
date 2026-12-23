#pragma once

#include <portcls.h>
#include <ksmedia.h>

#ifndef AIRE_PLACEMENT_NEW_DEFINED
#define AIRE_PLACEMENT_NEW_DEFINED
inline void* __cdecl operator new(size_t, void* p) noexcept { return p; }
inline void __cdecl operator delete(void*, void*) noexcept {}
#endif

#define AIRE_TOPO_POOL_TAG 'triA'

class AireMiniportTopology : public IMiniportTopology {
public:
    AireMiniportTopology();
    virtual ~AireMiniportTopology();

    // IUnknown
    STDMETHODIMP_(ULONG) AddRef() override;
    STDMETHODIMP_(ULONG) Release() override;
    STDMETHODIMP QueryInterface(REFIID InterfaceId, PVOID* Object) override;

    // IMiniport
    STDMETHODIMP GetDescription(PPCFILTER_DESCRIPTOR* OutFilterDescriptor) override;
    STDMETHODIMP DataRangeIntersection(
        ULONG PinId,
        PKSDATARANGE DataRange,
        PKSDATARANGE MatchingDataRange,
        ULONG OutputBufferLength,
        PVOID ResultantFormat,
        PULONG ResultantFormatLength
    ) override;

    // IMiniportTopology
    STDMETHODIMP Init(
        PUNKNOWN UnknownAdapter,
        PRESOURCELIST ResourceList,
        PPORTTOPOLOGY Port
    ) override;

private:
    LONG m_RefCount;
    PPORTTOPOLOGY m_Port;
};

NTSTATUS CreateAireMiniportTopology(PUNKNOWN* Unknown);
