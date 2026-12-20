module Arguments exposing (parse)

{-| A field of arguments, without shell expansion. Quotes group spaces
and adjacent quoted and unquoted segments belong to the same argument.
Backslashes in JSON Pointer names remain literal.
-}


parse : String -> Result String (List String)
parse source =
    if String.length source > 2048 || String.contains "\u{0000}" source then
        Err "Use at most 2,048 characters and no NUL in arguments."

    else
        split (String.toList source) Nothing Nothing []


split : List Char -> Maybe Char -> Maybe String -> List String -> Result String (List String)
split chars quote current reversed =
    let
        finish : () -> List String
        finish () =
            case current of
                Just arg ->
                    arg :: reversed

                Nothing ->
                    reversed
    in
    case chars of
        [] ->
            case quote of
                Nothing ->
                    Ok (List.reverse (finish ()))

                Just _ ->
                    Err "Close the quoted argument."

        ch :: rest ->
            if Just ch == quote then
                split rest Nothing current reversed

            else if quote == Nothing && (ch == '"' || ch == '\'') then
                split rest (Just ch) (Just (Maybe.withDefault "" current)) reversed

            else if quote == Nothing && (ch == ' ' || ch == '\t') then
                split rest Nothing Nothing (finish ())

            else
                split rest quote (Just (Maybe.withDefault "" current ++ String.fromChar ch)) reversed
