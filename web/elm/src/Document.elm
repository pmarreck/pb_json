module Document exposing (Direction(..), controls, difference, hex, label, limit, size)

import Bytes
import Bytes.Decode as Decode
import Bytes.Encode as Encode
import Json.Encode as Json


type Direction
    = Ordinary
    | Printable


limit : Int
limit =
    16384


controls : String
controls =
    List.range 0 31
        |> Json.list (Char.fromCode >> String.fromChar >> Json.string)
        |> Json.encode 0


size : String -> Int
size =
    Encode.string >> Encode.encode >> Bytes.width


label : String -> String
label source =
    case size source of
        1 ->
            "1 byte"

        n ->
            String.fromInt n ++ " bytes"


difference : Int -> Int -> String
difference plain pb =
    if plain == pb then
        "Same UTF-8 size"

    else
        let
            amount : Int
            amount =
                abs (pb - plain)

            tenths : Int
            tenths =
                round (1000 * toFloat amount / toFloat plain)

            percent : String
            percent =
                String.fromInt (tenths // 10) ++ "." ++ String.fromInt (modBy 10 tenths)
        in
        (if pb > plain then
            "PB +"

         else
            "PB −"
        )
            ++ String.fromInt amount
            ++ (if amount == 1 then
                    " byte ("

                else
                    " bytes ("
               )
            ++ percent
            ++ (if pb > plain then
                    "% larger)"

                else
                    "% smaller)"
               )


digit : Int -> String
digit n =
    String.slice n (n + 1) "0123456789ABCDEF"


hex : String -> String
hex source =
    let
        bytes : Bytes.Bytes
        bytes =
            Encode.encode (Encode.string source)

        step : ( Int, List String ) -> Decode.Decoder (Decode.Step ( Int, List String ) String)
        step ( remaining, parts ) =
            if remaining == 0 then
                Decode.succeed (Decode.Done (String.join " " (List.reverse parts)))

            else
                Decode.map
                    (\n -> Decode.Loop ( remaining - 1, (digit (n // 16) ++ digit (modBy 16 n)) :: parts ))
                    Decode.unsignedInt8
    in
    Decode.decode (Decode.loop ( Bytes.width bytes, [] ) step) bytes
        |> Maybe.withDefault "Unable to display bytes"
