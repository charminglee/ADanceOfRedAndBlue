#ifndef ADRB_TILES_H
#define ADRB_TILES_H

const vec2 TITLE_TILE_ORIGIN = vec2(384.0, 265.0);
const vec2 TITLE_TILE_PITCH = vec2(76.0, -76.0);

// 图案索引 0–8 从左上角开始，按行排列。local 使用贴图像素坐标。
vec3 drawTitleTile(sampler2D atlas, vec2 local, float index) {
    vec2 cell = vec2(mod(index, 3.0), floor(index / 3.0)) - 1.0;
    vec2 pixel = TITLE_TILE_ORIGIN + cell * abs(TITLE_TILE_PITCH) + local;
    return texture2D(atlas, pixel / vec2(1024.0, 512.0)).rgb;
}

vec3 drawMapTile(vec3 color, vec2 point, float scale, bool hasIcon, vec3 accent) {
    if (max(abs(point.x), abs(point.y)) >= scale * 35.0 / 76.0) {
        return color;
    }
    vec3 face = vec3(57.0, 72.0, 93.0) / 255.0;
    return hasIcon ? drawDiamondIcon(face, point, scale, accent) : face;
}

float trackTileConnector(vec2 p, vec2 direction, float halfWidth) {
    if (dot(direction, direction) < 0.5) {
        return 2.0;
    }
    float along = dot(p, direction);
    float side = abs(dot(p, vec2(-direction.y, direction.x)));
    return max(max(-along, along - 0.484), side - halfWidth);
}

vec4 trackTileInk(sampler2D icons, vec2 q, vec2 entry, vec2 exit, float index, float marker, float tempoFrame, float halfWidth) {
    vec2 corner = abs(q);
    float proportion = halfWidth / 0.27;
    float plate = max(max(corner.x, corner.y) - 0.36 * proportion, corner.x + corner.y - 0.60 * proportion);
    float edge = min(plate, min(trackTileConnector(q, entry, halfWidth), trackTileConnector(q, exit, halfWidth)));
    if (edge >= 0.042) {
        return vec4(0.0);
    }

    float shadow = 1.0 - smoothstep(0.008, 0.044, edge);
    float cover = 1.0 - smoothstep(-0.009, 0.009, edge);
    float rim = smoothstep(-0.055, -0.019, edge);

    vec3 edgeColor = vec3(0.48, 0.37, 0.29);
    vec3 face = vec3(0.19, 0.20, 0.22);
    if (index < -0.5) {
        edgeColor = vec3(0.23, 0.33, 0.36);
        face = vec3(0.092, 0.16, 0.18);
    } else if (index < 0.5) {
        edgeColor = COPPER;
        face = vec3(0.27, 0.19, 0.15);
    } else if (index < 1.5) {
        edgeColor = vec3(0.75, 0.64, 0.47);
        face = vec3(0.21, 0.20, 0.17);
    }

    float bevel = clamp(0.87 + 0.38 * q.y - 0.20 * q.x, 0.65, 1.12);
    vec3 ink = mix(face, edgeColor * bevel, rim);

    vec2 iconPoint = q / 1.5;
    if (marker == 2.0) {
        ink = drawCheckpointIcon(ink, iconPoint, TEAL);
    } else if (marker == 3.0) {
        ink = drawRabbitIcon(ink, icons, iconPoint, tempoFrame);
    } else if (marker == 5.0) {
        ink = drawSnailIcon(ink, icons, iconPoint, tempoFrame);
    } else if (marker == 6.0) {
        vec2 pausePoint = abs(iconPoint);
        if (abs(pausePoint.x - 0.073) < 0.036 && pausePoint.y < 0.135) {
            ink = BLUE;
        }
    } else if (marker == 7.0) {
        vec2 holdPoint = corner / 1.3;
        float stem = max(holdPoint.x - 0.16, holdPoint.y - 0.041);
        float tip = length(holdPoint - vec2(0.16, 0.0)) - 0.067;
        if (min(stem, tip) < 0.0) {
            ink = TEAL;
        }
    } else if (marker == 1.0 || marker == 4.0) {
        ink = drawTwirlIcon(ink, icons, iconPoint, marker == 4.0);
    }
    // 预乘颜色保留砖面遮住自身阴影的顺序。
    float shade = shadow * 0.72 * (1.0 - cover);
    return vec4(ink * cover + vec3(0.025, 0.031, 0.038) * shade, cover + shade);
}

#endif
