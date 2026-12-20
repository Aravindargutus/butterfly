# The tests build.sh built, registered with CTest one by one, for
# `butterfly collect` to run each on its own. This project compiles
# nothing: the instrumented executable and the test names are the ones
# build.sh recorded in build/build-info.txt, so run build.sh first.
#
# It sits at the example's root so that a run records this folder as its
# source root: the one `ingest --source-root` names (one source root,
# recorded and checked). Configure it out of the tree, naming the compiler
# that built the tests, for collect to identify:
#
#   cmake -S examples/c-per-test -B <dir> -DCMAKE_C_COMPILER=<compiler_instr_path>
cmake_minimum_required(VERSION 3.21)
project(c_per_test_tests NONE)
enable_testing()

set(_info "${CMAKE_SOURCE_DIR}/build/build-info.txt")
if(NOT EXISTS "${_info}")
  message(FATAL_ERROR "run examples/c-per-test/build.sh first: ${_info} is missing")
endif()
file(STRINGS "${_info}" _tests REGEX "^tests=")
string(REGEX REPLACE "^tests=" "" _tests "${_tests}")
string(REPLACE "," ";" _tests "${_tests}")
file(REAL_PATH "${CMAKE_SOURCE_DIR}/build/tests-instr" _exe)
foreach(_t IN LISTS _tests)
  add_test(NAME ${_t} COMMAND "${_exe}" ${_t})
endforeach()
