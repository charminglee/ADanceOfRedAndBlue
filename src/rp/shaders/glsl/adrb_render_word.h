// 前两个十位整数和第三个的低三位存于尾数，其余位存于指数。
highp vec3 decodeRenderWord(highp float word) {
    // 指数整体下移 64，避免除法转成乘倒数时把高位编码的倒数舍入为零。
    highp float value = abs(word) * 5.421010862427522e-20; // 2^-64
    highp float exponent = min(63.0, floor(log2(value)));
    highp float scale = exp2(exponent);
    if (value < scale) {
        exponent -= 1.0;
        scale *= 0.5;
    }
    highp float mantissa = (value / scale - 1.0) * 8388608.0;
    return vec3(
        mod(mantissa, 1024.0),
        mod(floor(mantissa / 1024.0), 1024.0),
        floor(mantissa / 1048576.0) + (exponent + 64.0) * 8.0
    );
}
