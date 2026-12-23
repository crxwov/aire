#include "miniport_topo.h"

namespace {

static KSDATARANGE g_TopoBridgeRange = {
    sizeof(KSDATARANGE),
    0,
    0,
    0,
    STATICGUIDOF(KSDATAFORMAT_TYPE_AUDIO),
    STATICGUIDOF(KSDATAFORMAT_SUBTYPE_ANALOG),
    STATICGUIDOF(KSDATAFORMAT_SPECIFIER_NONE)
};

static PKSDATARANGE g_TopoRangePtrs[] = {
    &g_TopoBridgeRange
};

static PCPIN_DESCRIPTOR g_TopoPins[] = {
    // Pin 0: External Microphone input node (enumerated as "aire microphone")
    {
        0, 0, 0,
        nullptr,
        {
            0, nullptr, 0, nullptr,
            SIZEOF_ARRAY(g_TopoRangePtrs), g_TopoRangePtrs,
            KSPIN_DATAFLOW_IN,
            KSPIN_COMMUNICATION_NONE,
            &KSNODETYPE_MICROPHONE,
            nullptr,
            0
        }
    },
    // Pin 1: Bridge output to WaveRT miniport
    {
        0, 0, 0,
        nullptr,
        {
            0, nullptr, 0, nullptr,
            SIZEOF_ARRAY(g_TopoRangePtrs), g_TopoRangePtrs,
            KSPIN_DATAFLOW_OUT,
            KSPIN_COMMUNICATION_NONE,
            &KSCATEGORY_AUDIO,
            nullptr,
            0
        }
    }
};

static PCCONNECTION_DESCRIPTOR g_TopoConnections[] = {
    { PCFILTER_NODE, 0, PCFILTER_NODE, 1 }
};

static PCFILTER_DESCRIPTOR g_TopoFilterDescriptor = {
    0,
    nullptr,
    sizeof(PCPIN_DESCRIPTOR),
    SIZEOF_ARRAY(g_TopoPins),
    g_TopoPins,
    sizeof(PCNODE_DESCRIPTOR),
    0,
    nullptr,
    SIZEOF_ARRAY(g_TopoConnections),
    g_TopoConnections,
    0,
    nullptr
};

} // namespace

AireMiniportTopology::AireMiniportTopology()
    : m_RefCount(1),
      m_Port(nullptr) {}

AireMiniportTopology::~AireMiniportTopology() {
    if (m_Port) {
        m_Port->Release();
        m_Port = nullptr;
    }
}

STDMETHODIMP_(ULONG) AireMiniportTopology::AddRef() {
    return static_cast<ULONG>(InterlockedIncrement(&m_RefCount));
}

STDMETHODIMP_(ULONG) AireMiniportTopology::Release() {
    LONG ref = InterlockedDecrement(&m_RefCount);
    if (ref == 0) {
        this->~AireMiniportTopology();
        ExFreePoolWithTag(this, AIRE_TOPO_POOL_TAG);
    }
    return static_cast<ULONG>(ref);
}

STDMETHODIMP AireMiniportTopology::QueryInterface(REFIID InterfaceId, PVOID* Object) {
    if (!Object) {
        return STATUS_INVALID_PARAMETER;
    }
    *Object = nullptr;
    if (IsEqualGUIDAligned(InterfaceId, IID_IUnknown) ||
        IsEqualGUIDAligned(InterfaceId, IID_IMiniport) ||
        IsEqualGUIDAligned(InterfaceId, IID_IMiniportTopology)) {
        *Object = static_cast<PMINIPORTTOPOLOGY>(this);
        AddRef();
        return STATUS_SUCCESS;
    }
    return STATUS_NOINTERFACE;
}

STDMETHODIMP AireMiniportTopology::GetDescription(PPCFILTER_DESCRIPTOR* OutFilterDescriptor) {
    if (!OutFilterDescriptor) {
        return STATUS_INVALID_PARAMETER;
    }
    *OutFilterDescriptor = &g_TopoFilterDescriptor;
    return STATUS_SUCCESS;
}

STDMETHODIMP AireMiniportTopology::DataRangeIntersection(
    ULONG,
    PKSDATARANGE,
    PKSDATARANGE,
    ULONG,
    PVOID,
    PULONG
) {
    return STATUS_NOT_IMPLEMENTED;
}

STDMETHODIMP AireMiniportTopology::Init(
    PUNKNOWN,
    PRESOURCELIST,
    PPORTTOPOLOGY Port
) {
    if (!Port) {
        return STATUS_INVALID_PARAMETER;
    }
    m_Port = Port;
    m_Port->AddRef();
    return STATUS_SUCCESS;
}

NTSTATUS CreateAireMiniportTopology(PUNKNOWN* Unknown) {
    if (!Unknown) {
        return STATUS_INVALID_PARAMETER;
    }
    PVOID mem = ExAllocatePool2(POOL_FLAG_NON_PAGED, sizeof(AireMiniportTopology), AIRE_TOPO_POOL_TAG);
    if (!mem) {
        return STATUS_INSUFFICIENT_RESOURCES;
    }
    auto* miniport = new (mem) AireMiniportTopology();
    *Unknown = static_cast<PUNKNOWN>(miniport);
    return STATUS_SUCCESS;
}
