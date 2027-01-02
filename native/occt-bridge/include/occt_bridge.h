#ifndef DRAFTEN_OCCT_BRIDGE_H
#define DRAFTEN_OCCT_BRIDGE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#if defined(_WIN32)
  #if defined(DRAFTEN_OCCT_BRIDGE_EXPORTS)
    #define DC_OCCT_API __declspec(dllexport)
  #else
    #define DC_OCCT_API __declspec(dllimport)
  #endif
#else
  #define DC_OCCT_API __attribute__((visibility("default")))
#endif

/* Status codes returned across the C ABI (no C++ exceptions may cross). */
typedef enum DcOcctStatus {
    DC_OCCT_OK = 0,
    DC_OCCT_ERR_INVALID_ARG = 1,
    DC_OCCT_ERR_UNAVAILABLE = 2,
    DC_OCCT_ERR_BREP_CHECK_FAILED = 3,
    DC_OCCT_ERR_EXCEPTION = 4,
    DC_OCCT_ERR_BUFFER_TOO_SMALL = 5
} DcOcctStatus;

/* Opaque handle holding an OCCT TopoDS_Shape + BRepTools_History metadata. */
typedef struct DcOcctShape DcOcctShape;

typedef struct DcOcctMassProps {
    double volume_mm3;
    double surface_area_mm2;
    double bbox_min[3];
    double bbox_max[3];
    int32_t is_valid_brep;
} DcOcctMassProps;

typedef struct DcOcctMeshCounts {
    uint32_t vertex_count;
    uint32_t tri_index_count;
    uint32_t edge_index_count;
} DcOcctMeshCounts;

/* History transition record derived from BRepTools_History. */
typedef struct DcOcctHistoryRecord {
    uint32_t from_local_index;
    uint32_t to_local_index;
    uint32_t transition_kind; /* 0 = Modified, 1 = Generated, 2 = Deleted */
} DcOcctHistoryRecord;

DC_OCCT_API int32_t dc_occt_is_available(void);
DC_OCCT_API const char* dc_occt_last_error(void);

DC_OCCT_API int32_t dc_occt_make_box(
    double ox, double oy, double oz,
    double width_mm, double depth_mm, double height_mm,
    DcOcctShape** out_shape
);

DC_OCCT_API int32_t dc_occt_make_cylinder(
    double ox, double oy, double oz,
    double radius_mm, double height_mm,
    DcOcctShape** out_shape
);

DC_OCCT_API int32_t dc_occt_make_sphere(
    double ox, double oy, double oz,
    double radius_mm,
    DcOcctShape** out_shape
);

DC_OCCT_API int32_t dc_occt_make_cone(
    double ox, double oy, double oz,
    double base_radius_mm, double top_radius_mm, double height_mm,
    DcOcctShape** out_shape
);

/* Stage 3C-1: Extrude a planar 2D polygon or exact circle along +normal * depth_mm. */
DC_OCCT_API int32_t dc_occt_extrude_profile(
    const double* uv_pairs,
    size_t point_count,
    int32_t is_circle,
    double circle_cx,
    double circle_cy,
    double circle_radius_mm,
    const double plane_origin[3],
    const double u_axis[3],
    const double v_axis[3],
    const double normal[3],
    double depth_mm,
    DcOcctShape** out_shape
);

/* Stage 3C-1: Revolve a planar 2D polygon or exact circle around a 3D axis. */
DC_OCCT_API int32_t dc_occt_revolve_profile(
    const double* uv_pairs,
    size_t point_count,
    int32_t is_circle,
    double circle_cx,
    double circle_cy,
    double circle_radius_mm,
    const double plane_origin[3],
    const double u_axis[3],
    const double v_axis[3],
    const double axis_origin[3],
    const double axis_dir[3],
    double angle_rad,
    DcOcctShape** out_shape
);

/* Stage 3C-1: Solid Boolean operation (0 = Union, 1 = Subtract, 2 = Intersect) with BRepTools_History counts. */
DC_OCCT_API int32_t dc_occt_boolean(
    int32_t op_kind,
    const DcOcctShape* base_shape,
    const DcOcctShape* tool_shape,
    DcOcctShape** out_shape,
    uint32_t* out_modified_faces,
    uint32_t* out_deleted_faces
);

/* Stage 3C-1: Constant-radius Fillet on edges matched by 3D midpoints, tracking BRepTools_History generated faces. */
DC_OCCT_API int32_t dc_occt_fillet_edges(
    const DcOcctShape* base_shape,
    const double* edge_midpoints_xyz,
    size_t edge_count,
    double radius_mm,
    DcOcctShape** out_shape,
    uint32_t* out_generated_faces
);

/* Stage 3C-1: Symmetric Chamfer on edges matched by 3D midpoints, tracking BRepTools_History generated faces. */
DC_OCCT_API int32_t dc_occt_chamfer_edges(
    const DcOcctShape* base_shape,
    const double* edge_midpoints_xyz,
    size_t edge_count,
    double distance_mm,
    DcOcctShape** out_shape,
    uint32_t* out_generated_faces
);

DC_OCCT_API int32_t dc_occt_check_brep(const DcOcctShape* shape, int32_t* out_valid);

DC_OCCT_API int32_t dc_occt_mass_properties(
    const DcOcctShape* shape,
    DcOcctMassProps* out_props
);

DC_OCCT_API int32_t dc_occt_tessellate_counts(
    const DcOcctShape* shape,
    double linear_deflection_mm,
    DcOcctMeshCounts* out_counts
);

DC_OCCT_API int32_t dc_occt_tessellate_fill(
    const DcOcctShape* shape,
    double linear_deflection_mm,
    double* out_positions, size_t positions_len,
    double* out_normals, size_t normals_len,
    uint32_t* out_face_indices, size_t face_indices_len,
    uint32_t* out_tri_indices, size_t tri_indices_len,
    uint32_t* out_edge_indices, size_t edge_indices_len
);

DC_OCCT_API void dc_occt_free_shape(DcOcctShape* shape);

#ifdef __cplusplus
}
#endif

#endif /* DRAFTEN_OCCT_BRIDGE_H */
