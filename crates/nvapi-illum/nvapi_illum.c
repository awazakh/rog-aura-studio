#include <stdint.h>
#include <string.h>
#include <windows.h>

typedef void* (*nvapi_qi_fn)(uint32_t id);
typedef int32_t (*nvapi_init_fn)(void);
typedef int32_t (*nvapi_enum_gpus_fn)(void** handles, int32_t* count);
typedef int32_t (*nvapi_get_name_fn)(void* handle, char* name64);
typedef int32_t (*nvapi_illum_ctrl_fn)(void* handle, void* params);

#pragma pack(push, 8)
typedef struct {
    uint32_t type;
    uint32_t ctrl_mode;
    uint8_t data[64];
    uint8_t rsvd_inner[64];
    uint8_t rsvd_outer[64];
} nv_illum_zone_t;

typedef struct {
    uint32_t version;
    uint32_t b_default_and_rsvd;
    uint32_t num_zones;
    uint8_t rsvd[64];
    nv_illum_zone_t zones[32];
} nv_illum_params_t;
#pragma pack(pop)

_Static_assert(sizeof(nv_illum_zone_t) == 200, "nv_illum_zone_t must match 200-byte NVAPI layout");
_Static_assert(sizeof(nv_illum_params_t) == 6476, "nv_illum_params_t must match 6476-byte NVAPI v1 layout");

#define NVAPI_VER_ILLUM_V1 ((1u << 16) | (uint32_t)sizeof(nv_illum_params_t))

typedef struct {
    nvapi_init_fn init;
    nvapi_enum_gpus_fn enum_gpus;
    nvapi_get_name_fn get_name;
    nvapi_illum_ctrl_fn get_ctrl;
    nvapi_illum_ctrl_fn set_ctrl;
} nv_api_table_t;

static nv_api_table_t g_api;
static int g_api_ready = 0;

static int load_nvapi(nv_api_table_t* out) {
    if (g_api_ready) {
        *out = g_api;
        return 0;
    }
    HMODULE dll = GetModuleHandleA("nvapi64.dll");
    if (!dll) {
        dll = LoadLibraryA("nvapi64.dll");
    }
    if (!dll) {
        return -1001;
    }
    nvapi_qi_fn qi = (nvapi_qi_fn)(void*)GetProcAddress(dll, "nvapi_QueryInterface");
    if (!qi) {
        return -1002;
    }
    g_api.init = (nvapi_init_fn)qi(0x0150E828u);
    g_api.enum_gpus = (nvapi_enum_gpus_fn)qi(0xE5AC921Fu);
    g_api.get_name = (nvapi_get_name_fn)qi(0xCEEE8E9Fu);
    g_api.get_ctrl = (nvapi_illum_ctrl_fn)qi(0x3DBF5764u);
    g_api.set_ctrl = (nvapi_illum_ctrl_fn)qi(0x197D065Eu);
    if (!g_api.init || !g_api.enum_gpus || !g_api.get_ctrl || !g_api.set_ctrl) {
        return -1003;
    }
    int32_t r = g_api.init();
    if (r != 0) {
        return r;
    }
    g_api_ready = 1;
    *out = g_api;
    return 0;
}

int32_t rog_nvapi_query_gpu0(
    char* out_name,
    uint32_t name_cap,
    uint32_t* out_zones,
    uint8_t* out_rgb_br
) {
    nv_api_table_t api;
    int32_t rc = load_nvapi(&api);
    if (rc != 0) {
        return rc;
    }

    void* handles[64];
    int32_t count = 0;
    rc = api.enum_gpus(handles, &count);
    if (rc != 0 || count <= 0) {
        return rc != 0 ? rc : -1004;
    }

    if (out_name && name_cap > 0) {
        char name_buf[64];
        memset(name_buf, 0, sizeof(name_buf));
        if (api.get_name && api.get_name(handles[0], name_buf) == 0) {
            name_buf[63] = '\0';
            uint32_t n = (uint32_t)strlen(name_buf);
            if (n >= name_cap) n = name_cap - 1;
            memcpy(out_name, name_buf, n);
            out_name[n] = '\0';
        }
    }

    nv_illum_params_t params;
    memset(&params, 0, sizeof(params));
    params.version = NVAPI_VER_ILLUM_V1;
    rc = api.get_ctrl(handles[0], &params);
    if (rc != 0) {
        return rc;
    }

    if (out_zones) {
        *out_zones = params.num_zones;
    }
    if (out_rgb_br && params.num_zones > 0) {
        uint32_t ztype = params.zones[0].type;
        if (ztype == 1u) {
            out_rgb_br[0] = params.zones[0].data[0];
            out_rgb_br[1] = params.zones[0].data[1];
            out_rgb_br[2] = params.zones[0].data[2];
            out_rgb_br[3] = params.zones[0].data[3];
        } else if (ztype == 3u) {
            uint8_t w = params.zones[0].data[3];
            out_rgb_br[0] = params.zones[0].data[0] ? params.zones[0].data[0] : w;
            out_rgb_br[1] = params.zones[0].data[1] ? params.zones[0].data[1] : w;
            out_rgb_br[2] = params.zones[0].data[2] ? params.zones[0].data[2] : w;
            out_rgb_br[3] = params.zones[0].data[4];
        } else {
            out_rgb_br[0] = 255;
            out_rgb_br[1] = 255;
            out_rgb_br[2] = 255;
            out_rgb_br[3] = params.zones[0].data[0];
        }
    }
    return 0;
}

int32_t rog_nvapi_set_gpu0(
    uint8_t r,
    uint8_t g,
    uint8_t b,
    uint8_t brightness,
    uint8_t is_off
) {
    nv_api_table_t api;
    int32_t rc = load_nvapi(&api);
    if (rc != 0) {
        return rc;
    }

    void* handles[64];
    int32_t count = 0;
    rc = api.enum_gpus(handles, &count);
    if (rc != 0 || count <= 0) {
        return rc != 0 ? rc : -1004;
    }

    nv_illum_params_t params;
    memset(&params, 0, sizeof(params));
    params.version = NVAPI_VER_ILLUM_V1;
    rc = api.get_ctrl(handles[0], &params);
    if (rc != 0) {
        return rc;
    }

    uint8_t br = is_off ? 0 : (brightness > 100 ? 100 : brightness);
    uint8_t all_zero = (is_off || (r == 0 && g == 0 && b == 0) || br == 0) ? 1 : 0;
    uint32_t nz = params.num_zones;
    if (nz > 32) nz = 32;

    for (uint32_t i = 0; i < nz; ++i) {
        uint32_t ztype = params.zones[i].type;
        params.zones[i].ctrl_mode = 0u; /* NV_GPU_CLIENT_ILLUM_CTRL_MODE_MANUAL */
        memset(params.zones[i].data, 0, sizeof(params.zones[i].data));

        if (ztype == 1u) { /* RGB */
            params.zones[i].data[0] = is_off ? 0 : r;
            params.zones[i].data[1] = is_off ? 0 : g;
            params.zones[i].data[2] = is_off ? 0 : b;
            params.zones[i].data[3] = all_zero ? 0 : br;
        } else if (ztype == 3u) { /* RGBW */
            uint8_t rr = is_off ? 0 : r;
            uint8_t gg = is_off ? 0 : g;
            uint8_t bb = is_off ? 0 : b;
            uint8_t ww = 0;
            if (!all_zero) {
                uint8_t min_v = rr < gg ? (rr < bb ? rr : bb) : (gg < bb ? gg : bb);
                uint8_t max_v = rr > gg ? (rr > bb ? rr : bb) : (gg > bb ? gg : bb);
                if ((max_v - min_v) <= 10) {
                    ww = (uint8_t)(((uint16_t)max_v + (uint16_t)min_v) / 2u);
                    rr = 0;
                    gg = 0;
                    bb = 0;
                }
            }
            params.zones[i].data[0] = rr;
            params.zones[i].data[1] = gg;
            params.zones[i].data[2] = bb;
            params.zones[i].data[3] = ww;
            params.zones[i].data[4] = all_zero ? 0 : br;
        } else if (ztype == 2u || ztype == 4u) { /* COLOR_FIXED / SINGLE_COLOR */
            params.zones[i].data[0] = all_zero ? 0 : br;
        }
    }

    return api.set_ctrl(handles[0], &params);
}
