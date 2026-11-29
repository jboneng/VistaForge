//! Where everything sits in the GPU renderer's scene data: one array of 32-bit words. The
//! same names are given to the shader as constants, so the packer and the shader agree.

macro_rules! layout {
    ($($name:ident = $val:expr;)*) => {
        $(#[allow(dead_code)] pub const $name: u32 = $val;)*
        /// The constants as WGSL source.
        pub fn wgsl() -> String {
            let mut s = String::new();
            $(s.push_str(&format!("const {}: u32 = {}u;\n", stringify!($name), $name));)*
            s
        }
    };
}

layout! {
    // marks a missing offset or index
    NONE = 0xFFFF_FFFF;

    // ---- header (word 0) ----
    // camera: its axes, projection and lens; positions are stored relative to the camera
    H_CAM_RIGHT = 0;
    H_CAM_UP = 3;
    H_CAM_FWD = 6;
    H_CAM_PROJ = 9;
    H_CAM_FOV = 10;
    H_ZOOM = 11;
    H_PAN = 13;
    H_ORTHO_W = 15;
    H_APERTURE = 16;
    H_FOCUS = 17;
    H_DOF = 18;
    H_CAM_POS = 19;
    // sky
    S_ATMOS = 32;
    S_FLAT = 33;
    S_DOME = 36;
    S_HORIZON = 39;
    S_SPREAD = 42;
    S_SUN_DIR = 43;
    S_SUN_INT = 46;
    S_HALO_COL = 47;
    S_GLOW_EXP = 50;
    S_DISC_R = 51;
    S_SUN_VISIBLE = 52;
    S_RINGS = 53;
    S_RING_INT = 54;
    S_RING_W = 55;
    S_DISC_COL = 56;
    S_CUM_ON = 59;
    S_CUM_H = 60;
    S_CUM_COL = 61;
    S_STR_ON = 64;
    S_STR_H = 65;
    S_STR_COL = 66;
    S_COVER = 69;
    S_AMP = 70;
    S_FREQ = 71;
    S_COFF = 72;
    S_TURB = 74;
    S_CLOUD_SHADOWS = 75;
    S_HAZE = 76;
    S_HAZE_COL = 77;
    S_HAZE_START = 80;
    S_HAZE_SCALE = 81;
    S_FOG_AMT = 82;
    S_FOG_H = 83;
    S_FOG_COL = 84;
    S_RAINBOW = 87;
    S_RB_DIST = 88;
    S_RB_VIS = 89;
    S_AMBIENT = 90;
    S_SHADOW_INT = 93;
    S_SKY_LIGHT = 94;
    S_STARS = 95;
    S_SUN_LIGHT = 96;
    S_SUN_ELEV = 99;
    S_HORIZON_RAW = 100;
    S_DOME_RAW = 103;
    S_SUN_SPREAD = 106;
    // scene tables
    H_N_OBJ = 112;
    H_OBJ_OFF = 113;
    H_N_NODES = 114;
    H_NODES_OFF = 115;
    H_ITEMS_OFF = 116;
    H_N_UNB = 117;
    H_UNB_OFF = 118;
    H_N_LIGHTS = 119;
    H_LIGHTS_OFF = 120;
    H_MAX_DEPTH = 121;
    H_SOFT = 122;
    H_PIC_OFF = 123;
    H_N_WATER = 124;
    H_WATER_OFF = 125;
    H_PIXEL = 126;
    H_PHOTONS = 127;
    H_PH_RADIUS = 130;
    H_BEAMS = 131;
    // the noise lattice table (256 words)
    H_TABLE = 192;
    HEADER_LEN = 448;

    // ---- search tree node: box, where to go on a miss, a leaf's items ----
    NODE_STRIDE = 9;
    N_MISS = 6;
    N_FIRST = 7;
    N_COUNT = 8;

    // ---- object record ----
    OBJ_STRIDE = 64;
    O_KIND = 0;
    O_PARAM = 1;
    O_DATA = 2;
    O_M = 3;
    O_INV = 12;
    O_NM = 21;
    O_POS = 30;
    O_LO = 33;
    O_HI = 36;
    O_HAS_BOX = 39;
    O_BOOL = 40;
    O_GROUP = 41;
    O_MAT = 42;
    O_PARTS = 43;
    O_NPARTS = 44;
    O_SHADOW = 45;
    O_NEG_OFF = 46;
    O_NEG_N = 47;
    O_ISECT_OFF = 48;
    O_ISECT_N = 49;
    O_SCALE = 50;
    O_SCENE_IDX = 53;
    O_CSG = 54;
    O_WAVES = 55;
    O_PARTICLES = 56;
    O_MELT_OFF = 57;
    O_MELT_N = 58;
    O_MELTED = 59;
    // shape kinds
    K_SPHERE = 0;
    K_CUBE = 1;
    K_CYLINDER = 2;
    K_CONE = 3;
    K_PYRAMID = 4;
    K_TORUS = 5;
    K_DISC = 6;
    K_SQUARE = 7;
    K_PLANE = 8;
    K_TERRAIN = 9;
    K_MESH = 10;
    K_BLOB = 11;
    // booleans
    B_NEUTRAL = 0;
    B_POSITIVE = 1;
    B_NEGATIVE = 2;
    B_INTERSECT = 3;

    // ---- material record ----
    MAT_STRIDE = 30;
    M_DIFF = 0;
    M_AMB = 3;
    M_SPEC = 6;
    M_TRANS = 9;
    M_DIFFUSE = 12;
    M_AMBIENT = 13;
    M_SPECULAR = 14;
    M_EXP = 15;
    M_METAL = 16;
    M_TRANSP = 17;
    M_REFL = 18;
    M_IOR = 19;
    M_BUMP = 20;
    M_FLAGS = 21;
    M_GLOW = 22;
    M_TEX = 25;
    M_MAPS = 26;
    M_DISP = 27;
    M_VOL = 28;
    MF_TEX_DIFFUSE = 1;
    MF_TEX_BUMP = 2;
    MF_TEX_AMBIENT = 4;
    MF_RECEIVE = 8;
    MF_CAST = 16;
    MF_FRESNEL = 32;

    // ---- picture maps of a material: projection, tile, offset, then eight slots of
    // (picture, strength, invert) in the order colour, bump, normal, specular,
    // reflection, transparency, glow, environment ----
    P_PROJ = 0;
    P_TILE = 1;
    P_OFFSET = 3;
    P_SLOTS = 5;
    MAPS_STRIDE = 29;
    SLOT_COLOR = 0;
    SLOT_BUMP = 1;
    SLOT_NORMAL = 2;
    SLOT_SPECULAR = 3;
    SLOT_REFLECTION = 4;
    SLOT_TRANSPARENCY = 5;
    SLOT_GLOW = 6;
    SLOT_ENV = 7;
    // a picture: width, height, high dynamic range, texels
    PIC_STRIDE = 4;

    // ---- procedural texture ----
    T_NCOMP = 0;
    T_BLEND = 1;
    T_MAPPING = 2;
    T_INVSCALE = 3;
    T_SCALE = 4;
    T_HAS_OUT = 5;
    T_OUT_FILTER = 6;
    T_OUT_COLS = 11;
    T_OUT_FLAT = 20;
    T_OUT_MIX = 21;
    T_OCT0 = 22;
    T_COMPS = 24;
    // one component
    COMP_STRIDE = 58;
    C_BASIS = 0;
    C_DIM = 1;
    C_OCT = 2;
    C_COMB = 3;
    C_FREQ = 4;
    C_ROT = 7;
    C_WARP = 11;
    C_LOW = 12;
    C_HIGH = 13;
    C_GAIN = 14;
    C_COLA = 15;
    C_COLB = 18;
    C_HASMID = 21;
    C_COLMID = 22;
    C_HASLIN = 25;
    C_LIN = 26;
    C_HASMAT = 28;
    C_MAT = 29;
    C_HASFILT = 38;
    C_FILT = 39;
    C_HASPH = 43;
    C_PHMAT = 44;
    C_PHBASIS = 53;
    C_PHDIM = 54;
    C_PHOCT = 55;
    C_PHCOMB = 56;
    C_PHAMT = 57;

    // ---- terrain ----
    TR_N = 0;
    TR_HMIN = 1;
    TR_HMAX = 2;
    TR_NB = 3;
    TR_H = 4;
    TR_BMIN = 5;
    TR_BMAX = 6;
    TR_GRAD = 7;
    TR_USEGRAD = 8;
    TR_SHIFT = 9;
    TR_SMOOTH = 10;
    TR_SYM = 11;
    TERRAIN_BLOCK = 8;

    // ---- triangle model ----
    ME_NTRI = 0;
    ME_POS = 1;
    ME_NORM = 2;
    ME_NNORM = 3;
    ME_COL = 4;
    ME_TRIS = 5;
    ME_NODES = 6;
    ME_ORDER = 7;
    ME_UV = 8;
    ME_NUV = 9;

    // ---- light ----
    LIGHT_STRIDE = 44;
    L_KIND = 0;
    L_CE = 1;
    L_TAN = 2;
    L_COLOR = 3;
    L_INT = 6;
    L_FALLOFF = 7;
    L_RANGE = 8;
    L_EDGE = 9;
    L_SHADOWS = 10;
    L_SIZE = 11;
    L_POS = 12;
    L_ROT = 15;
    L_AXIS = 24;
    L_INV = 27;
    L_SCALE = 36;
    L_GEL = 39;
    L_GEL_SIZE = 40;
    L_GEL_SIN = 41;
    L_GEL_COS = 42;
    L_BEAM = 43;

    // ---- volume of a material ----
    V_DENSITY = 0;
    V_EDGE = 1;
    V_FUZZ = 2;
    V_SCALE = 3;
    V_STRETCH = 4;
    V_DETAIL = 5;
    V_FIRE = 6;
    V_FIRE_STR = 7;
    V_SELF = 8;
    V_SEED = 9;

    // ---- metaballs: count, threshold, then per part B (9), b0 (3), strength ----
    BL_N = 0;
    BL_THR = 1;
    BL_PARTS = 2;
    BL_STRIDE = 13;

    // ---- waves: then (kx, kz, amplitude, phase, length) per train, swell then ripples ----
    W_NSWELL = 0;
    W_NRIP = 1;
    W_SHARP = 2;
    W_SHIFT = 3;
    W_REACH = 4;
    W_STEEP = 5;
    W_STEEPMAX = 6;
    W_SPREAD = 7;
    W_FOAM = 8;
    W_FOAMCOL = 9;
    W_SHORTEST = 12;
    W_TRAINS = 13;

    // ---- particles: tree nodes and grains (end a, end b, radius, tint) ----
    PA_NODES = 0;
    PA_GRAINS = 1;
    GRAIN_STRIDE = 10;

    // ---- photons in a k-d tree: position, direction, power, then the split axis (bits 0-1),
    // whether there is a left (4) and a right (8) side, and where the right side starts; the
    // left side follows its node, and the box round the node and everything below it ----
    PHOTON_STRIDE = 17;
    PH_FLAGS = 9;
    PH_RIGHT = 10;
    PH_LO = 11;
    PH_HI = 14;
}
