# The CMake that comes with Visual Studio 2022 doesn't know how to ask its own
# compiler for C23, which Prism (speech through screen readers) needs.
if(CMAKE_VERSION VERSION_LESS 4.0)
  set(CMAKE_C23_STANDARD_COMPILE_OPTION "-std:clatest")
  set(CMAKE_C23_EXTENSION_COMPILE_OPTION "-std:clatest")
endif()

# wxWidgets goes by an option of its own for the static Visual C++ runtime
# that .cargo/config.toml asks for.
set(wxBUILD_USE_STATIC_RUNTIME ON CACHE BOOL "" FORCE)
