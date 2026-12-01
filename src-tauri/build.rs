fn main() {
    // tauri_build는 icons/가 바뀌어도 다시 돌지 않아서, exe에 예전 아이콘이 그대로 남는다.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build()
}
