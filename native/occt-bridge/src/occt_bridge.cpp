#define DRAFTEN_OCCT_BRIDGE_EXPORTS
#include "occt_bridge.h"

#include <cmath>
#include <exception>
#include <limits>
#include <string>
#include <vector>

#if defined(DRAFTEN_HAS_OCCT) && DRAFTEN_HAS_OCCT == 1
#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeShape.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepTools.hxx>
#include <BRepTools_History.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Poly_Triangulation.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_IndexedDataMapOfShapeListOfShape.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListIteratorOfListOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>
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

bool is_finite_vec3(const double v[3]) {
    return v != nullptr && std::isfinite(v[0]) && std::isfinite(v[1]) && std::isfinite(v[2]);
}

bool is_nonzero_vec3(const double v[3]) {
    if (!is_finite_vec3(v)) {
        return false;
    }
    const double n2 = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    return n2 > 1e-18;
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
    if (shape.IsNull()) {
        set_error("OCCT produced a null TopoDS_Shape");
        return DC_OCCT_ERR_BREP_CHECK_FAILED;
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

bool build_profile_face(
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
    TopoDS_Face& out_face
) {
    auto map_uv = [&](double u, double v) -> gp_Pnt {
        return gp_Pnt(
            plane_origin[0] + u * u_axis[0] + v * v_axis[0],
            plane_origin[1] + u * u_axis[1] + v * v_axis[1],
            plane_origin[2] + u * u_axis[2] + v * v_axis[2]
        );
    };

    if (is_circle != 0) {
        if (!is_finite_positive(circle_radius_mm) || !std::isfinite(circle_cx) || !std::isfinite(circle_cy)) {
            set_error("invalid circle profile parameters");
            return false;
        }
        const gp_Pnt center3d = map_uv(circle_cx, circle_cy);
        const gp_Dir n_dir(normal[0], normal[1], normal[2]);
        const gp_Dir u_dir(u_axis[0], u_axis[1], u_axis[2]);
        const gp_Ax2 ax2(center3d, n_dir, u_dir);
        const gp_Circ circ(ax2, circle_radius_mm);
        BRepBuilderAPI_MakeEdge me(circ);
        if (!me.IsDone()) {
            set_error("BRepBuilderAPI_MakeEdge(gp_Circ) failed");
            return false;
        }
        BRepBuilderAPI_MakeWire mw(me.Edge());
        if (!mw.IsDone()) {
            set_error("BRepBuilderAPI_MakeWire(circle) failed");
            return false;
        }
        BRepBuilderAPI_MakeFace mf(mw.Wire(), Standard_True);
        if (!mf.IsDone()) {
            set_error("BRepBuilderAPI_MakeFace(circle) failed");
            return false;
        }
        out_face = mf.Face();
        return true;
    }

    if (uv_pairs == nullptr || point_count < 3) {
        set_error("polygon profile requires at least 3 UV vertices");
        return false;
    }
    BRepBuilderAPI_MakePolygon poly;
    for (size_t i = 0; i < point_count; ++i) {
        const double u = uv_pairs[i * 2 + 0];
        const double v = uv_pairs[i * 2 + 1];
        if (!std::isfinite(u) || !std::isfinite(v)) {
            set_error("non-finite UV coordinate in polygon profile");
            return false;
        }
        poly.Add(map_uv(u, v));
    }
    poly.Close();
    if (!poly.IsDone()) {
        set_error("BRepBuilderAPI_MakePolygon failed");
        return false;
    }
    BRepBuilderAPI_MakeFace mf(poly.Wire(), Standard_True);
    if (!mf.IsDone()) {
        set_error("BRepBuilderAPI_MakeFace(polygon) failed");
        return false;
    }
    out_face = mf.Face();
    return true;
}

Handle(BRepTools_History) record_maker_history(BRepBuilderAPI_MakeShape& mk, const TopoDS_Shape& source) {
    Handle(BRepTools_History) hist = new BRepTools_History();
    for (TopAbs_ShapeEnum kind : {TopAbs_FACE, TopAbs_EDGE}) {
        TopTools_IndexedMapOfShape map;
        TopExp::MapShapes(source, kind, map);
        for (int i = 1; i <= map.Extent(); ++i) {
            const TopoDS_Shape& s = map(i);
            if (mk.IsDeleted(s)) {
                hist->Remove(s);
                continue;
            }
            const TopTools_ListOfShape& mods = mk.Modified(s);
            for (TopTools_ListIteratorOfListOfShape it(mods); it.More(); it.Next()) {
                hist->AddModified(s, it.Value());
            }
            const TopTools_ListOfShape& gens = mk.Generated(s);
            for (TopTools_ListIteratorOfListOfShape it(gens); it.More(); it.Next()) {
                hist->AddGenerated(s, it.Value());
            }
        }
    }
    return hist;
}

bool find_closest_edge_by_midpoint(
    const TopoDS_Shape& shape,
    const double target_xyz[3],
    TopoDS_Edge& out_edge
) {
    TopTools_IndexedMapOfShape edge_map;
    TopExp::MapShapes(shape, TopAbs_EDGE, edge_map);
    if (edge_map.Extent() == 0) {
        return false;
    }
    const gp_Pnt target(target_xyz[0], target_xyz[1], target_xyz[2]);
    double best_d2 = std::numeric_limits<double>::infinity();
    int best_idx = 0;

    for (int i = 1; i <= edge_map.Extent(); ++i) {
        const TopoDS_Edge edge = TopoDS::Edge(edge_map(i));
        if (BRep_Tool::Degenerated(edge)) {
            continue;
        }
        BRepAdaptor_Curve curve(edge);
        const double u_mid = 0.5 * (curve.FirstParameter() + curve.LastParameter());
        const gp_Pnt mid = curve.Value(u_mid);
        const double d2 = mid.SquareDistance(target);
        if (d2 < best_d2) {
            best_d2 = d2;
            best_idx = i;
        }
    }
    if (best_idx == 0) {
        return false;
    }
    out_edge = TopoDS::Edge(edge_map(best_idx));
    return true;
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
        gp_Pnt center(ox, oy, oz + radius_mm);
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
) {
    try {
        if (!is_finite_vec3(plane_origin) || !is_nonzero_vec3(u_axis) ||
            !is_nonzero_vec3(v_axis) || !is_nonzero_vec3(normal) ||
            !is_finite_positive(depth_mm) || out_shape == nullptr) {
            set_error("invalid extrude_profile parameters");
            return DC_OCCT_ERR_INVALID_ARG;
        }
#if defined(DRAFTEN_HAS_OCCT) && DRAFTEN_HAS_OCCT == 1
        TopoDS_Face face;
        if (!build_profile_face(
                uv_pairs, point_count, is_circle, circle_cx, circle_cy, circle_radius_mm,
                plane_origin, u_axis, v_axis, normal, face)) {
            return DC_OCCT_ERR_INVALID_ARG;
        }
        const gp_Dir n_dir(normal[0], normal[1], normal[2]);
        const gp_Vec prism_vec(n_dir.XYZ() * depth_mm);
        BRepPrimAPI_MakePrism mk(face, prism_vec, Standard_True);
        mk.Build();
        if (!mk.IsDone()) {
            set_error("BRepPrimAPI_MakePrism failed");
            return DC_OCCT_ERR_BREP_CHECK_FAILED;
        }
        Handle(BRepTools_History) hist = record_maker_history(mk, face);
        return validate_and_wrap(mk.Shape(), hist, out_shape);
#else
        (void)uv_pairs;
        (void)point_count;
        (void)is_circle;
        (void)circle_cx;
        (void)circle_cy;
        (void)circle_radius_mm;
        set_error("OCCT bridge built without OpenCASCADE headers/libraries");
        return DC_OCCT_ERR_UNAVAILABLE;
#endif
    } catch (const std::exception& e) {
        set_error(std::string("std::exception in dc_occt_extrude_profile: ") + e.what());
        return DC_OCCT_ERR_EXCEPTION;
    } catch (...) {
        set_error("C++ / OCCT exception in dc_occt_extrude_profile");
        return DC_OCCT_ERR_EXCEPTION;
    }
}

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
) {
    try {
        if (!is_finite_vec3(plane_origin) || !is_nonzero_vec3(u_axis) ||
            !is_nonzero_vec3(v_axis) || !is_finite_vec3(axis_origin) ||
            !is_nonzero_vec3(axis_dir) || !is_finite_positive(angle_rad) ||
            out_shape == nullptr) {
            set_error("invalid revolve_profile parameters");
            return DC_OCCT_ERR_INVALID_ARG;
        }
#if defined(DRAFTEN_HAS_OCCT) && DRAFTEN_HAS_OCCT == 1
        const double n_arr[3] = {
            u_axis[1] * v_axis[2] - u_axis[2] * v_axis[1],
            u_axis[2] * v_axis[0] - u_axis[0] * v_axis[2],
            u_axis[0] * v_axis[1] - u_axis[1] * v_axis[0]
        };
        TopoDS_Face face;
        if (!build_profile_face(
                uv_pairs, point_count, is_circle, circle_cx, circle_cy, circle_radius_mm,
                plane_origin, u_axis, v_axis, n_arr, face)) {
            return DC_OCCT_ERR_INVALID_ARG;
        }
        const gp_Ax1 rev_ax(
            gp_Pnt(axis_origin[0], axis_origin[1], axis_origin[2]),
            gp_Dir(axis_dir[0], axis_dir[1], axis_dir[2])
        );
        BRepPrimAPI_MakeRevol mk(face, rev_ax, angle_rad, Standard_True);
        mk.Build();
        if (!mk.IsDone()) {
            set_error("BRepPrimAPI_MakeRevol failed");
            return DC_OCCT_ERR_BREP_CHECK_FAILED;
        }
        Handle(BRepTools_History) hist = record_maker_history(mk, face);
        return validate_and_wrap(mk.Shape(), hist, out_shape);
#else
        (void)uv_pairs;
        (void)point_count;
        (void)is_circle;
        (void)circle_cx;
        (void)circle_cy;
        (void)circle_radius_mm;
        set_error("OCCT bridge built without OpenCASCADE headers/libraries");
        return DC_OCCT_ERR_UNAVAILABLE;
#endif
    } catch (const std::exception& e) {
        set_error(std::string("std::exception in dc_occt_revolve_profile: ") + e.what());
        return DC_OCCT_ERR_EXCEPTION;
    } catch (...) {
        set_error("C++ / OCCT exception in dc_occt_revolve_profile");
        return DC_OCCT_ERR_EXCEPTION;
    }
}

DC_OCCT_API int32_t dc_occt_boolean(
    int32_t op_kind,
    const DcOcctShape* base_shape,
    const DcOcctShape* tool_shape,
    DcOcctShape** out_shape,
    uint32_t* out_modified_faces,
    uint32_t* out_deleted_faces
) {
    try {
        if (base_shape == nullptr || tool_shape == nullptr || out_shape == nullptr ||
            op_kind < 0 || op_kind > 2) {
            set_error("invalid arguments to dc_occt_boolean");
            return DC_OCCT_ERR_INVALID_ARG;
        }
#if defined(DRAFTEN_HAS_OCCT) && DRAFTEN_HAS_OCCT == 1
        const auto* base_impl = reinterpret_cast<const DcOcctShapeImpl*>(base_shape);
        const auto* tool_impl = reinterpret_cast<const DcOcctShapeImpl*>(tool_shape);

        TopoDS_Shape res_shape;
        Handle(BRepTools_History) hist;

        if (op_kind == 0) {
            BRepAlgoAPI_Fuse mk(base_impl->shape, tool_impl->shape);
            mk.Build();
            if (!mk.IsDone()) {
                set_error("BRepAlgoAPI_Fuse failed");
                return DC_OCCT_ERR_BREP_CHECK_FAILED;
            }
            res_shape = mk.Shape();
            hist = mk.History();
        } else if (op_kind == 1) {
            BRepAlgoAPI_Cut mk(base_impl->shape, tool_impl->shape);
            mk.Build();
            if (!mk.IsDone()) {
                set_error("BRepAlgoAPI_Cut failed");
                return DC_OCCT_ERR_BREP_CHECK_FAILED;
            }
            res_shape = mk.Shape();
            hist = mk.History();
        } else {
            BRepAlgoAPI_Common mk(base_impl->shape, tool_impl->shape);
            mk.Build();
            if (!mk.IsDone()) {
                set_error("BRepAlgoAPI_Common failed");
                return DC_OCCT_ERR_BREP_CHECK_FAILED;
            }
            res_shape = mk.Shape();
            hist = mk.History();
        }

        uint32_t mod_cnt = 0;
        uint32_t del_cnt = 0;
        if (!hist.IsNull()) {
            TopTools_IndexedMapOfShape fmap;
            TopExp::MapShapes(base_impl->shape, TopAbs_FACE, fmap);
            for (int i = 1; i <= fmap.Extent(); ++i) {
                const TopoDS_Shape& f = fmap(i);
                if (hist->IsRemoved(f)) {
                    ++del_cnt;
                } else if (!hist->Modified(f).IsEmpty()) {
                    ++mod_cnt;
                }
            }
        }
        if (out_modified_faces != nullptr) {
            *out_modified_faces = mod_cnt;
        }
        if (out_deleted_faces != nullptr) {
            *out_deleted_faces = del_cnt;
        }
        return validate_and_wrap(res_shape, hist, out_shape);
#else
        (void)out_modified_faces;
        (void)out_deleted_faces;
        set_error("OCCT bridge built without OpenCASCADE headers/libraries");
        return DC_OCCT_ERR_UNAVAILABLE;
#endif
    } catch (const std::exception& e) {
        set_error(std::string("std::exception in dc_occt_boolean: ") + e.what());
        return DC_OCCT_ERR_EXCEPTION;
    } catch (...) {
        set_error("C++ / OCCT exception in dc_occt_boolean");
        return DC_OCCT_ERR_EXCEPTION;
    }
}

DC_OCCT_API int32_t dc_occt_fillet_edges(
    const DcOcctShape* base_shape,
    const double* edge_midpoints_xyz,
    size_t edge_count,
    double radius_mm,
    DcOcctShape** out_shape,
    uint32_t* out_generated_faces
) {
    try {
        if (base_shape == nullptr || edge_midpoints_xyz == nullptr || edge_count == 0 ||
            !is_finite_positive(radius_mm) || out_shape == nullptr) {
            set_error("invalid arguments to dc_occt_fillet_edges");
            return DC_OCCT_ERR_INVALID_ARG;
        }
#if defined(DRAFTEN_HAS_OCCT) && DRAFTEN_HAS_OCCT == 1
        const auto* base_impl = reinterpret_cast<const DcOcctShapeImpl*>(base_shape);
        BRepFilletAPI_MakeFillet mk(base_impl->shape);
        std::vector<TopoDS_Edge> matched_edges;
        matched_edges.reserve(edge_count);

        for (size_t i = 0; i < edge_count; ++i) {
            TopoDS_Edge edge;
            if (!find_closest_edge_by_midpoint(base_impl->shape, &edge_midpoints_xyz[i * 3], edge)) {
                set_error("no B-Rep edge found on shape for fillet");
                return DC_OCCT_ERR_INVALID_ARG;
            }
            mk.Add(radius_mm, edge);
            matched_edges.push_back(edge);
        }
        mk.Build();
        if (!mk.IsDone()) {
            set_error("BRepFilletAPI_MakeFillet failed");
            return DC_OCCT_ERR_BREP_CHECK_FAILED;
        }
        uint32_t gen_cnt = 0;
        for (const auto& e : matched_edges) {
            gen_cnt += static_cast<uint32_t>(mk.Generated(e).Extent());
        }
        if (out_generated_faces != nullptr) {
            *out_generated_faces = gen_cnt;
        }
        Handle(BRepTools_History) hist = record_maker_history(mk, base_impl->shape);
        return validate_and_wrap(mk.Shape(), hist, out_shape);
#else
        (void)out_generated_faces;
        set_error("OCCT bridge built without OpenCASCADE headers/libraries");
        return DC_OCCT_ERR_UNAVAILABLE;
#endif
    } catch (const std::exception& e) {
        set_error(std::string("std::exception in dc_occt_fillet_edges: ") + e.what());
        return DC_OCCT_ERR_EXCEPTION;
    } catch (...) {
        set_error("C++ / OCCT exception in dc_occt_fillet_edges");
        return DC_OCCT_ERR_EXCEPTION;
    }
}

DC_OCCT_API int32_t dc_occt_chamfer_edges(
    const DcOcctShape* base_shape,
    const double* edge_midpoints_xyz,
    size_t edge_count,
    double distance_mm,
    DcOcctShape** out_shape,
    uint32_t* out_generated_faces
) {
    try {
        if (base_shape == nullptr || edge_midpoints_xyz == nullptr || edge_count == 0 ||
            !is_finite_positive(distance_mm) || out_shape == nullptr) {
            set_error("invalid arguments to dc_occt_chamfer_edges");
            return DC_OCCT_ERR_INVALID_ARG;
        }
#if defined(DRAFTEN_HAS_OCCT) && DRAFTEN_HAS_OCCT == 1
        const auto* base_impl = reinterpret_cast<const DcOcctShapeImpl*>(base_shape);
        TopTools_IndexedDataMapOfShapeListOfShape edge_faces;
        TopExp::MapShapesAndAncestors(base_impl->shape, TopAbs_EDGE, TopAbs_FACE, edge_faces);

        BRepFilletAPI_MakeChamfer mk(base_impl->shape);
        std::vector<TopoDS_Edge> matched_edges;
        matched_edges.reserve(edge_count);

        for (size_t i = 0; i < edge_count; ++i) {
            TopoDS_Edge edge;
            if (!find_closest_edge_by_midpoint(base_impl->shape, &edge_midpoints_xyz[i * 3], edge)) {
                set_error("no B-Rep edge found on shape for chamfer");
                return DC_OCCT_ERR_INVALID_ARG;
            }
            if (!edge_faces.Contains(edge) || edge_faces.FindFromKey(edge).IsEmpty()) {
                set_error("matched chamfer edge has no ancestor face");
                return DC_OCCT_ERR_INVALID_ARG;
            }
            const TopoDS_Face adj_face = TopoDS::Face(edge_faces.FindFromKey(edge).First());
            mk.Add(distance_mm, distance_mm, edge, adj_face);
            matched_edges.push_back(edge);
        }
        mk.Build();
        if (!mk.IsDone()) {
            set_error("BRepFilletAPI_MakeChamfer failed");
            return DC_OCCT_ERR_BREP_CHECK_FAILED;
        }
        uint32_t gen_cnt = 0;
        for (const auto& e : matched_edges) {
            gen_cnt += static_cast<uint32_t>(mk.Generated(e).Extent());
        }
        if (out_generated_faces != nullptr) {
            *out_generated_faces = gen_cnt;
        }
        Handle(BRepTools_History) hist = record_maker_history(mk, base_impl->shape);
        return validate_and_wrap(mk.Shape(), hist, out_shape);
#else
        (void)out_generated_faces;
        set_error("OCCT bridge built without OpenCASCADE headers/libraries");
        return DC_OCCT_ERR_UNAVAILABLE;
#endif
    } catch (const std::exception& e) {
        set_error(std::string("std::exception in dc_occt_chamfer_edges: ") + e.what());
        return DC_OCCT_ERR_EXCEPTION;
    } catch (...) {
        set_error("C++ / OCCT exception in dc_occt_chamfer_edges");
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
