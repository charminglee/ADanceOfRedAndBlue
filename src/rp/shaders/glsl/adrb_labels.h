float labelMask(vec2 local, float row) {
    if (any(lessThan(local, vec2(0.0))) || any(greaterThan(local, vec2(1.0)))) {
        return 0.0;
    }
    // 第 0–14 行左侧存放校准字图，第 17–22 行右侧存放通关结算，第 23 行左侧存放开始提示。
    if ((row < 15.0 && local.x < 112.0 / 512.0)
        || (row >= 17.0 && row <= 22.0 && local.x >= 384.0 / 512.0)
        || (row == 23.0 && local.x < 224.0 / 512.0)) {
        return 0.0;
    }
    vec2 atlas = vec2(local.x, (row + clamp(local.y, 0.02, 0.98)) / 32.0);
    return texture2D(TEXTURE_0, atlas).a;
}
