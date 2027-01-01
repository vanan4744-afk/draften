cmake_minimum_required(VERSION 3.20)
project(draften_occt_bridge LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

# Dynamic LGPL-2.1 linking policy (AGENTS.md §4.7, §5):
# Open CASCADE (OCCT) is loaded as a shared library so Draften core stays
# clean, small, and LGPL-compliant. Users/installers may upgrade OCCT libs.
find_package(OpenCASCADE QUIET)

if(NOT OpenCASCADE_FOUND)
    message(STATUS "OpenCASCADE not found; building stub-check library only (returns OCCT_ERR_UNAVAILABLE).")
endif()

add_library(draften_occt_bridge SHARED
    src/occt_bridge.cpp
)

target_include_directories(draften_occt_bridge PUBLIC
    ${CMAKE_CURRENT_SOURCE_DIR}/include
)

if(OpenCASCADE_FOUND)
    target_compile_definitions(draften_occt_bridge PRIVATE DRAFTEN_HAS_OCCT=1)
    target_include_directories(draften_occt_bridge PRIVATE ${OpenCASCADE_INCLUDE_DIR})
    target_link_libraries(draften_occt_bridge PRIVATE
        TKernel
        TKMath
        TKBRep
        TKTopAlgo
        TKPrim
        TKMesh
        TKShHealing
        TKBO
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
