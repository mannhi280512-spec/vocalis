# Khắc phục bug upstream cmake-rs 0.1.58 trên Visual Studio generator:
# cmake-rs lọc bỏ /O2 bằng skip_arg() nhưng lại ghi đè CMAKE_{C,CXX}_FLAGS_RELEASE.
# Generator expression dưới đây chỉ bật /O2 cho cấu hình Release (không ảnh hưởng compiler-ID probe).
add_compile_options($<$<AND:$<COMPILE_LANGUAGE:C,CXX>,$<CONFIG:Release>>:/O2>)
