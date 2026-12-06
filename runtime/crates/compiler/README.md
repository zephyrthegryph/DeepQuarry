# rustydream-compiler

Small facade separating the server from a concrete DM compiler. The first
adapter is OpenDream; future native-DM or DMB loaders can implement `Compiler`
without changing runtime crates.
