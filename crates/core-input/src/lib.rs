#![deny(unsafe_op_in_unsafe_fn)]

//! Thực thi đầu vào Windows: SendInput (chuột đa màn hình, bàn phím VK/scancode,
//! ModifierGuard RAII), gõ Unicode NFC, clipboard fallback, phát hiện IME và UIPI.
