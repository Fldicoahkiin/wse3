// `flora`, `grass` and the same without shadows: leaves and blades, which turn every way and are as bright on every
// side. `SUN` is their share of the sun, and `THROUGH` what still comes through leaves in the shade.

fn technique(v: Varying) -> Lit {
    let texel = picture(v.uv);
    let color = decoded(texel.rgb) * v.color.rgb;
    var alpha = texel.a * v.color.a * material.color.a;
    // Pixels with less than this are left out.
    alpha = select(0.0, alpha, texel.a >= LEAST);
    if FADES {
        // Gone at 50 metres, from half of it on.
        alpha *= saturate((1.0 - distance(v.world, frame.eye.xyz) / 50.0) * 2.0);
    }
    if !IN_LIGHT {
        return Lit(vec3f(0.0), color * material.color.rgb, alpha);
    }
    let sun = sun().color;
    let direct = SUN * open_to_scene(v) * sun * material.color.rgb;
    return Lit(direct * color, (ambient_flat() + THROUGH * sun) * color, alpha);
}
