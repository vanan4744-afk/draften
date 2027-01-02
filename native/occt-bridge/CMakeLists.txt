cmake_minimum_required(VERSION 3.20)
project(draften_occt_bridge LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

option(DRAFTEN_REQUIRE_OCCT "Fail CMake configuration if OpenCASCADE headers/libraries are missing" OFF)

# Dynamic LGPL-2.1 linking policy (AGENTS.md §4.7, §5):
# Open CASCADE (OCCT) is loaded as a shared library so Draften core stays
# clean, small, and LGPL-compliant. Users/installers may upgrade OCCT libs.
find_package(OpenCASCADE QUIET)

if(NOT OpenCASCADE_FOUND)
    find_path(OCCT_FALLBACK_INCLUDE_DIR
        NAMES Standard_Version.hxx
        PATHS /usr/include/opencascade /usr/local/include/opencascade
    )
    find_library(OCCT_FALLBACK_TKERNEL NAMES TKernel)
    if(OCCT_FALLBACK_INCLUDE_DIR AND OCCT_FALLBACK_TKERNEL)
        set(OpenCASCADE_FOUND TRUE)
        set(OpenCASCADE_INCLUDE_DIR "${OCCT_FALLBACK_INCLUDE_DIR}")
        message(STATUS "Found OpenCASCADE via system include/lib fallback: ${OpenCASCADE_INCLUDE_DIR}")
    endif()
endif()

if(NOT OpenCASCADE_FOUND)
    if(DRAFTEN_REQUIRE_OCCT)
        message(FATAL_ERROR "DRAFTEN_REQUIRE_OCCT=ON, but OpenCASCADE was not found.")
    endif()
    message(STATUS "OpenCASCADE not found; building stub-check library only (returns DC_OCCT_ERR_UNAVAILABLE).")
endif()

add_library(draften_occt_bridge SHARED
    src/occt_bridge.cpp
)

target_include_directories(draften_occt_bridge PUBLIC
    ${CMAKE_CURRENT_SOURCE_DIR}/include
)

if(OpenCASCADE_FOUND)
    target_compile_definitions(draften_occt_bridge PRIVATE DRAFTEN_HAS_OCCT=1)
    target_include_directories(draften_occt_bridge SYSTEM PRIVATE ${OpenCASCADE_INCLUDE_DIR})
    if(DEFINED OpenCASCADE_LIBRARY_DIR AND EXISTS "${OpenCASCADE_LIBRARY_DIR}")
        target_link_directories(draften_occt_bridge PRIVATE "${OpenCASCADE_LIBRARY_DIR}")
    endif()
    target_link_libraries(draften_occt_bridge PRIVATE
        TKernel
        TKMath
        TKG2d
        TKG3d
        TKGeomBase
        TKGeomAlgo
        TKBRep
        TKTopAlgo
        TKPrim
        TKBO
        TKBool
        TKFillet
        TKMesh
        TKShHealing
    )
else()
    target_compile_definitions(draften_occt_bridge PRIVATE DRAFTEN_HAS_OCCT=0)
endif()

if(MSVC)
    target_compile_options(draften_occt_bridge PRIVATE /W4 /EHsc)
else()
    target_compile_options(draften_occt_bridge PRIVATE -Wall -Wextra -Wpedantic)
endif()

install(TARGETS draften_occt_bridge
    LIBRARY DESTINATION lib
    RUNTIME DESTINATION bin
    ARCHIVE DESTINATION lib
)
