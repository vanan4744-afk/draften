#define DRAFTEN_OCCT_BRIDGE_EXPORTS
#include "occt_bridge.h"

#include <cmath>
#include <exception>
#include <string>
#include <vector>

#if defined(DRAFTEN_HAS_OCCT) && DRAFTEN_HAS_OCCT == 1
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepTools.hxx>
#include <BRepTools_History.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Poly_Triangulation.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#endif

namespace {

thread_local std::string g_last_error;

void set_error(const std::string& msg) {
    g_last_error = msg;
}

bool is_finite_positive(double v) {
    return std::isfinite(v) && v > 0.0;
}

bool is_finite_non_negative(double v) {
    return std::isfinite(v) && v >= 0.0;
}

bool is_finite_point(double x, double y, double z) {
    return std::isfinite(x) && std::isfinite(y) && std::isfinite(z);
}

#if defined(DRAFTEN_HAS_OCCT) && DRAFTEN_HAS_OCCT == 1
struct DcOcctShapeImpl {
    TopoDS_Shape shape;
    Handle(BRepTools_History) history;
};

int32_t validate_and_wrap(const TopoDS_Shape& shape,
                          const Handle(BRepTools_History)& history,
                          DcOcctShape** out_shape) {
    if (out_shape == nullptr) {
        set_error("out_shape pointer is null");
        return DC_OCCT_ERR_INVALID_ARG;
    }
    BRepCheck_Analyzer analyzer(shape, Standard_True);
    if (!analyzer.IsValid()) {
        set_error("BRepCheck_Analyzer reported invalid solid topology");
        return DC_OCCT_ERR_BREP_CHECK_FAILED;
    }
    auto* handle = new DcOcctShapeImpl{shape, history};
    *out_shape = reinterpret_cast<DcOcctShape*>(handle);
    return DC_OCCT_OK;
}

void build_mesh_buffers(
    const TopoDS_Shape& shape,
    double linear_deflection_mm,
    std::vector<double>& positions,
    std::vector<double>& normals,
    std::vector<uint32_t>& face_indices,
    std::vector<uint32_t>& tri_indices,
    std::vector<uint32_t>& edge_indices
) {
    BRepMesh_IncrementalMesh mesher(shape, linear_deflection_mm, Standard_False, 0.35, Standard_True);
    (void)mesher;

    uint32_t face_idx = 0;
    for (TopExp_Explorer exp(shape, TopAbs_FACE); exp.More(); exp.Next(), ++face_idx) {
        const TopoDS_Face face = TopoDS::Face(exp.Current());
        TopLoc_Location loc;
        const Handle(Poly_Triangulation) tri = BRep_Tool::Triangulation(face, loc);
        if (tri.IsNull()) {
            continue;
        }
        const gp_Trsf trsf = loc.Transformation();
        const bool reversed = (face.Orientation() == TopAbs_REVERSED);
        const uint32_t base_v = static_cast<uint32_t>(positions.size() / 3);
        const int nb_nodes = tri->NbNodes();
        const int nb_tris = tri->NbTriangles();

        for (int i = 1; i <= nb_nodes; ++i) {
            const gp_Pnt p = tri->Node(i).Transformed(trsf);
            positions.push_back(p.X());
            positions.push_back(p.Y());
            positions.push_back(p.Z());
            normals.push_back(0.0);
            normals.push_back(0.0);
            normals.push_back(0.0);
            face_indices.push_back(face_idx);
        }

        for (int t = 1; t <= nb_tris; ++t) {
            int n1 = 0, n2 = 0, n3 = 0;
            tri->Triangle(t).Get(n1, n2, n3);
            if (reversed) {
                std::swap(n2, n3);
            }
            const uint32_t i0 = base_v + static_cast<uint32_t>(n1 - 1);
            const uint32_t i1 = base_v + static_cast<uint32_t>(n2 - 1);
            const uint32_t i2 = base_v + static_cast<uint32_t>(n3 - 1);
            tri_indices.push_back(i0);
            tri_indices.push_back(i1);
            tri_indices.push_back(i2);

            const double ax = positions[i1 * 3 + 0] - positions[i0 * 3 + 0];
            const double ay = positions[i1 * 3 + 1] - positions[i0 * 3 + 1];
            const double az = positions[i1 * 3 + 2] - positions[i0 * 3 + 2];
            const double bx = positions[i2 * 3 + 0] - positions[i0 * 3 + 0];
            const double by = positions[i2 * 3 + 1] - positions[i0 * 3 + 1];
            const double bz = positions[i2 * 3 + 2] - positions[i0 * 3 + 2];
            const double nx = ay * bz - az * by;
            const double ny = az * bx - ax * bz;
            const double nz = ax * by - ay * bx;
            for (uint32_t idx : {i0, i1, i2}) {
                normals[idx * 3 + 0] += nx;
                normals[idx * 3 + 1] += ny;
                normals[idx * 3 + 2] += nz;
            }
        }
    }

    const size_t v_count = positions.size() / 3;
    for (size_t i = 0; i < v_count; ++i) {
        const double nx = normals[i * 3 + 0];
        const double ny = normals[i * 3 + 1];
        const double nz = normals[i * 3 + 2];
        const double len = std::sqrt(nx * nx + ny * ny + nz * nz);
        if (len > 1e-12) {
            normals[i * 3 + 0] = nx / len;
            normals[i * 3 + 1] = ny / len;
            normals[i * 3 + 2] = nz / len;
        } else {
            normals[i * 3 + 2] = 1.0;
        }
    }
    (void)edge_indices;
}
#endif

} // namespace

extern "C" {

DC_OCCT_API int32_t dc_occt_is_available(void) {
#if defined(DRAFTEN_HAS_OCCT) && DRAFTEN_HAS_OCCT == 1
    return 1;
#else
    return 0;
#endif
}

DC_OCCT_API const char* dc_occt_last_error(void) {
    return g_last_error.c_str();
}

DC_OCCT_API int32_t dc_occt_make_box(
    double ox, double oy, double oz,
    double width_mm, double depth_mm, double height_mm,
    DcOcctShape** out_shape
) {
    try {
        if (!is_finite_point(ox, oy, oz) || !is_finite_positive(width_mm) ||
            !is_finite_positive(depth_mm) || !is_finite_positive(height_mm) ||
            out_shape == nullptr) {
            set_error("invalid box parameters");
            return DC_OCCT_ERR_INVALID_ARG;
        }
#if defined(DRAFTEN_HAS_OCCT) && DRAFTEN_HAS_OCCT == 1
        gp_Pnt p1(ox - width_mm * 0.5, oy - depth_mm * 0.5, oz);
        gp_Pnt p2(ox + width_mm * 0.5, oy + depth_mm * 0.5, oz + height_mm);
        BRepPrimAPI_MakeBox mk(p1, p2);
        mk.Build();
        if (!mk.IsDone()) {
            set_error("BRepPrimAPI_MakeBox failed");
            return DC_OCCT_ERR_BREP_CHECK_FAILED;
        }
        return validate_and_wrap(mk.Shape(), new BRepTools_History(), out_shape);
#else
        set_error("OCCT bridge built without OpenCASCADE headers/libraries");
        return DC_OCCT_ERR_UNAVAILABLE;
#endif
    } catch (const std::exception& e) {
        set_error(std::string("std::exception in dc_occt_make_box: ") + e.what());
        return DC_OCCT_ERR_EXCEPTION;
    } catch (...) {
        set_error("unknown C++ exception in dc_occt_make_box");
        return DC_OCCT_ERR_EXCEPTION;
    }
}

DC_OCCT_API int32_t dc_occt_make_cylinder(
    double ox, double oy, double oz,
    double radius_mm, double height_mm,
    DcOcctShape** out_shape
) {
    try {
        if (!is_finite_point(ox, oy, oz) || !is_finite_positive(radius_mm) ||
            !is_finite_positive(height_mm) || out_shape == nullptr) {
            set_error("invalid cylinder parameters");
            return DC_OCCT_ERR_INVALID_ARG;
        }
#if defined(DRAFTEN_HAS_OCCT) && DRAFTEN_HAS_OCCT == 1
        gp_Ax2 ax(gp_Pnt(ox, oy, oz), gp_Dir(0.0, 0.0, 1.0));
        BRepPrimAPI_MakeCylinder mk(ax, radius_mm, height_mm);
        mk.Build();
        if (!mk.IsDone()) {
            set_error("BRepPrimAPI_MakeCylinder failed");
            return DC_OCCT_ERR_BREP_CHECK_FAILED;
        }
        return validate_and_wrap(mk.Shape(), new BRepTools_History(), out_shape);
#else
        set_error("OCCT bridge built without OpenCASCADE headers/libraries");
        return DC_OCCT_ERR_UNAVAILABLE;
#endif
    } catch (const std::exception& e) {
        set_error(std::string("std::exception in dc_occt_make_cylinder: ") + e.what());
        return DC_OCCT_ERR_EXCEPTION;
    } catch (...) {
        set_error("unknown C++ exception in dc_occt_make_cylinder");
        return DC_OCCT_ERR_EXCEPTION;
    }
}

DC_OCCT_API int32_t dc_occt_make_sphere(
    double ox, double oy, double oz,
    double radius_mm,
    DcOcctShape** out_shape
) {
    try {
        if (!is_finite_point(ox, oy, oz) || !is_finite_positive(radius_mm) ||
            out_shape == nullptr) {
            set_error("invalid sphere parameters");
            return DC_OCCT_ERR_INVALID_ARG;
        }
#if defined(DRAFTEN_HAS_OCCT) && DRAFTEN_HAS_OCCT == 1
        gp_Pnt center(ox, oy, oz);
        BRepPrimAPI_MakeSphere mk(center, radius_mm);
        mk.Build();
        if (!mk.IsDone()) {
            set_error("BRepPrimAPI_MakeSphere failed");
            return DC_OCCT_ERR_BREP_CHECK_FAILED;
        }
        return validate_and_wrap(mk.Shape(), new BRepTools_History(), out_shape);
#else
        set_error("OCCT bridge built without OpenCASCADE headers/libraries");
        return DC_OCCT_ERR_UNAVAILABLE;
#endif
    } catch (const std::exception& e) {
        set_error(std::string("std::exception in dc_occt_make_sphere: ") + e.what());
        return DC_OCCT_ERR_EXCEPTION;
    } catch (...) {
        set_error("unknown C++ exception in dc_occt_make_sphere");
        return DC_OCCT_ERR_EXCEPTION;
    }
}

DC_OCCT_API int32_t dc_occt_make_cone(
    double ox, double oy, double oz,
    double base_radius_mm, double top_radius_mm, double height_mm,
    DcOcctShape** out_shape
) {
    try {
        if (!is_finite_point(ox, oy, oz) || !is_finite_positive(base_radius_mm) ||
            !is_finite_non_negative(top_radius_mm) || !is_finite_positive(height_mm) ||
            out_shape == nullptr) {
            set_error("invalid cone parameters");
            return DC_OCCT_ERR_INVALID_ARG;
        }
#if defined(DRAFTEN_HAS_OCCT) && DRAFTEN_HAS_OCCT == 1
        gp_Ax2 ax(gp_Pnt(ox, oy, oz), gp_Dir(0.0, 0.0, 1.0));
        BRepPrimAPI_MakeCone mk(ax, base_radius_mm, top_radius_mm, height_mm);
        mk.Build();
        if (!mk.IsDone()) {
            set_error("BRepPrimAPI_MakeCone failed");
            return DC_OCCT_ERR_BREP_CHECK_FAILED;
        }
        return validate_and_wrap(mk.Shape(), new BRepTools_History(), out_shape);
#else
        set_error("OCCT bridge built without OpenCASCADE headers/libraries");
        return DC_OCCT_ERR_UNAVAILABLE;
#endif
    } catch (const std::exception& e) {
        set_error(std::string("std::exception in dc_occt_make_cone: ") + e.what());
        return DC_OCCT_ERR_EXCEPTION;
    } catch (...) {
        set_error("unknown C++ exception in dc_occt_make_cone");
        return DC_OCCT_ERR_EXCEPTION;
    }
}

DC_OCCT_API int32_t dc_occt_check_brep(const DcOcctShape* shape, int32_t* out_valid) {
    try {
        if (shape == nullptr || out_valid == nullptr) {
            set_error("null shape or out_valid pointer");
            return DC_OCCT_ERR_INVALID_ARG;
        }
#if defined(DRAFTEN_HAS_OCCT) && DRAFTEN_HAS_OCCT == 1
        const auto* impl = reinterpret_cast<const DcOcctShapeImpl*>(shape);
        BRepCheck_Analyzer analyzer(impl->shape, Standard_True);
        *out_valid = analyzer.IsValid() ? 1 : 0;
        return DC_OCCT_OK;
#else
        set_error("OCCT bridge built without OpenCASCADE headers/libraries");
        return DC_OCCT_ERR_UNAVAILABLE;
#endif
    } catch (...) {
        set_error("C++ exception in dc_occt_check_brep");
        return DC_OCCT_ERR_EXCEPTION;
    }
}

DC_OCCT_API int32_t dc_occt_mass_properties(
    const DcOcctShape* shape,
    DcOcctMassProps* out_props
) {
    try {
        if (shape == nullptr || out_props == nullptr) {
            set_error("null shape or out_props pointer");
            return DC_OCCT_ERR_INVALID_ARG;
        }
#if defined(DRAFTEN_HAS_OCCT) && DRAFTEN_HAS_OCCT == 1
        const auto* impl = reinterpret_cast<const DcOcctShapeImpl*>(shape);
        GProp_GProps vol_props;
        BRepGProp::VolumeProperties(impl->shape, vol_props);
        GProp_GProps surf_props;
        BRepGProp::SurfaceProperties(impl->shape, surf_props);
        Bnd_Box bbox;
        BRepBndLib::Add(impl->shape, bbox);
        double xmin = 0, ymin = 0, zmin = 0, xmax = 0, ymax = 0, zmax = 0;
        if (!bbox.IsVoid()) {
            bbox.Get(xmin, ymin, zmin, xmax, ymax, zmax);
        }
        BRepCheck_Analyzer analyzer(impl->shape, Standard_True);
        out_props->volume_mm3 = vol_props.Mass();
        out_props->surface_area_mm2 = surf_props.Mass();
        out_props->bbox_min[0] = xmin;
        out_props->bbox_min[1] = ymin;
        out_props->bbox_min[2] = zmin;
        out_props->bbox_max[0] = xmax;
        out_props->bbox_max[1] = ymax;
        out_props->bbox_max[2] = zmax;
        out_props->is_valid_brep = analyzer.IsValid() ? 1 : 0;
        return DC_OCCT_OK;
#else
        set_error("OCCT bridge built without OpenCASCADE headers/libraries");
        return DC_OCCT_ERR_UNAVAILABLE;
#endif
    } catch (...) {
        set_error("C++ exception in dc_occt_mass_properties");
        return DC_OCCT_ERR_EXCEPTION;
    }
}

DC_OCCT_API int32_t dc_occt_tessellate_counts(
    const DcOcctShape* shape,
    double linear_deflection_mm,
    DcOcctMeshCounts* out_counts
) {
    try {
        if (shape == nullptr || out_counts == nullptr || !is_finite_positive(linear_deflection_mm)) {
            set_error("invalid arguments to dc_occt_tessellate_counts");
            return DC_OCCT_ERR_INVALID_ARG;
        }
#if defined(DRAFTEN_HAS_OCCT) && DRAFTEN_HAS_OCCT == 1
        const auto* impl = reinterpret_cast<const DcOcctShapeImpl*>(shape);
        std::vector<double> pos, norm;
        std::vector<uint32_t> fids, tris, edges;
        build_mesh_buffers(impl->shape, linear_deflection_mm, pos, norm, fids, tris, edges);
        out_counts->vertex_count = static_cast<uint32_t>(pos.size() / 3);
        out_counts->tri_index_count = static_cast<uint32_t>(tris.size());
        out_counts->edge_index_count = static_cast<uint32_t>(edges.size());
        return DC_OCCT_OK;
#else
        set_error("OCCT bridge built without OpenCASCADE headers/libraries");
        return DC_OCCT_ERR_UNAVAILABLE;
#endif
    } catch (...) {
        set_error("C++ exception in dc_occt_tessellate_counts");
        return DC_OCCT_ERR_EXCEPTION;
    }
}

DC_OCCT_API int32_t dc_occt_tessellate_fill(
    const DcOcctShape* shape,
    double linear_deflection_mm,
    double* out_positions, size_t positions_len,
    double* out_normals, size_t normals_len,
    uint32_t* out_face_indices, size_t face_indices_len,
    uint32_t* out_tri_indices, size_t tri_indices_len,
    uint32_t* out_edge_indices, size_t edge_indices_len
) {
    try {
        if (shape == nullptr || !is_finite_positive(linear_deflection_mm)) {
            set_error("invalid arguments to dc_occt_tessellate_fill");
            return DC_OCCT_ERR_INVALID_ARG;
        }
#if defined(DRAFTEN_HAS_OCCT) && DRAFTEN_HAS_OCCT == 1
        const auto* impl = reinterpret_cast<const DcOcctShapeImpl*>(shape);
        std::vector<double> pos, norm;
        std::vector<uint32_t> fids, tris, edges;
        build_mesh_buffers(impl->shape, linear_deflection_mm, pos, norm, fids, tris, edges);
        if (positions_len < pos.size() || normals_len < norm.size() ||
            face_indices_len < fids.size() || tri_indices_len < tris.size() ||
            edge_indices_len < edges.size()) {
            set_error("caller output buffer too small");
            return DC_OCCT_ERR_BUFFER_TOO_SMALL;
        }
        std::copy(pos.begin(), pos.end(), out_positions);
        std::copy(norm.begin(), norm.end(), out_normals);
        std::copy(fids.begin(), fids.end(), out_face_indices);
        std::copy(tris.begin(), tris.end(), out_tri_indices);
        std::copy(edges.begin(), edges.end(), out_edge_indices);
        return DC_OCCT_OK;
#else
        (void)out_positions;
        (void)positions_len;
        (void)out_normals;
        (void)normals_len;
        (void)out_face_indices;
        (void)face_indices_len;
        (void)out_tri_indices;
        (void)tri_indices_len;
        (void)out_edge_indices;
        (void)edge_indices_len;
        set_error("OCCT bridge built without OpenCASCADE headers/libraries");
        return DC_OCCT_ERR_UNAVAILABLE;
#endif
    } catch (...) {
        set_error("C++ exception in dc_occt_tessellate_fill");
        return DC_OCCT_ERR_EXCEPTION;
    }
}

DC_OCCT_API void dc_occt_free_shape(DcOcctShape* shape) {
    try {
#if defined(DRAFTEN_HAS_OCCT) && DRAFTEN_HAS_OCCT == 1
        delete reinterpret_cast<DcOcctShapeImpl*>(shape);
#else
        (void)shape;
#endif
    } catch (...) {
        // Never allow exceptions to escape free functions.
    }
}

} // extern "C"
