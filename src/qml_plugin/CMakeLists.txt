cmake_minimum_required(VERSION 3.22)
project(cachy_ports_bridge LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)

find_package(Qt6 REQUIRED COMPONENTS Core Gui Qml DBus)

add_library(CachyPortsBridge MODULE
    cachy_bridge.h
    cachy_bridge.cpp
)

target_link_libraries(CachyPortsBridge PRIVATE
    Qt6::Core
    Qt6::Gui
    Qt6::Qml
    Qt6::DBus
)

set_target_properties(CachyPortsBridge PROPERTIES
    PREFIX "lib"
    OUTPUT_NAME "CachyPortsBridge"
    LIBRARY_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/org/cachy/ports/bridge"
)

configure_file(
    "${CMAKE_CURRENT_SOURCE_DIR}/qmldir"
    "${CMAKE_BINARY_DIR}/org/cachy/ports/bridge/qmldir"
    COPYONLY
)
